use crate::{
    error::{CliCleanError, Result},
    model::{self, BrewInfo},
    types::BrewPackage,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use tokio::process::Command;
use tokio::{fs, sync::OnceCell};

pub struct BrewClient {
    brew_path: String,
    installed_info: OnceCell<BrewInfo>,
}

impl BrewClient {
    pub fn new(brew_path: Option<String>) -> Result<Self> {
        let path = brew_path.unwrap_or_else(|| "brew".to_string().into());
        Ok(Self {
            brew_path: path,
            installed_info: OnceCell::new(),
        })
    }

    /// Check if Homebrew is installed
    pub async fn verify_installed(&self) -> Result<()> {
        let output = Command::new(&self.brew_path)
            .arg("--version")
            .output()
            .await
            .map_err(|_| CliCleanError::HomebrewNotFound)?;

        if !output.status.success() {
            return Err(CliCleanError::HomebrewNotFound.into());
        }

        Ok(())
    }

    async fn get_installed_info(&self) -> Result<&BrewInfo> {
        self.installed_info
            .get_or_try_init(async || {
                let output = Command::new(&self.brew_path)
                    .args(["info", "--json=v2", "--installed"])
                    .output()
                    .await
                    .map_err(|e| CliCleanError::CommandExecutionFailed(e.to_string()))?;

                if !output.status.success() {
                    return Err(CliCleanError::CommandExecutionFailed(
                        String::from_utf8_lossy(&output.stderr).to_string(),
                    )
                    .into());
                }

                let json: model::BrewInfo = serde_json::from_slice(&output.stdout)
                    .map_err(|e| CliCleanError::BrewJsonParseError(e.to_string()))?;
                Ok(json)
            })
            .await
    }

    pub async fn list_used_taps(&self) -> Result<HashSet<&str>> {
        let json = self.get_installed_info().await?;
        let mut set = HashSet::new();

        for formula in json.formulae.iter() {
            set.insert(formula.tap.as_str());
        }

        for cask in json.casks.iter() {
            set.insert(cask.tap.as_str());
        }

        Ok(set)
    }

    /// List all installed Homebrew packages
    pub async fn list_installed_formulae(&self) -> Result<Vec<BrewPackage>> {
        let json = self.get_installed_info().await?;

        let mut packages = Vec::new();

        for formula in json.formulae.iter() {
            let model::BrewFormula {
                name,
                full_name,
                dependencies,
                tap,
                versions,
            } = formula;

            packages.push(BrewPackage {
                name: name.clone(),
                full_name: full_name.clone(),
                tap: tap.clone(),
                version: versions.stable.clone(),
                binaries: Vec::new(), // Will be filled later
                dependencies: dependencies.clone(),
            });
        }

        Ok(packages)
    }

    /// Get all binaries installed by a package
    /// Uses direct filesystem crawling instead of `brew list` for better performance
    pub async fn get_package_binaries(&self, package: &str) -> Result<Vec<String>> {
        // Determine Homebrew prefix based on architecture
        let cellar_paths = [
            format!("/opt/homebrew/Cellar/{}", package),
            format!("/usr/local/Cellar/{}", package),
        ];

        let mut binaries = Vec::new();

        for cellar_path in &cellar_paths {
            let package_path = Path::new(cellar_path);

            // Check if package directory exists
            if !package_path.exists() {
                continue;
            }

            // Find bin directory within the package
            // Structure is typically: /Cellar/<package>/<version>/bin/
            if let Ok(mut versions) = fs::read_dir(package_path).await {
                while let Ok(Some(version_entry)) = versions.next_entry().await {
                    let bin_path = version_entry.path().join("bin");

                    if bin_path.exists() && bin_path.is_dir() {
                        if let Ok(mut bin_entries) = fs::read_dir(&bin_path).await {
                            while let Ok(Some(entry)) = bin_entries.next_entry().await {
                                let path = entry.path();
                                // Only include files (binaries), not directories
                                if path.is_file() {
                                    if let Some(binary_name) = path.file_name() {
                                        if let Some(name_str) = binary_name.to_str() {
                                            binaries.push(name_str.to_string());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // If we found binaries, no need to check alternative paths
            if !binaries.is_empty() {
                break;
            }
        }

        Ok(binaries)
    }

    /// Build a map of binary name to package name
    pub async fn build_binary_map(
        &self,
        packages: &[BrewPackage],
    ) -> Result<HashMap<String, String>> {
        let mut map = HashMap::new();

        for package in packages {
            let binaries = self.get_package_binaries(&package.name).await?;
            for binary in binaries {
                map.insert(binary, package.name.clone().into());
            }
        }

        Ok(map)
    }

    /// Uninstall a package
    pub async fn uninstall_package(&self, package: &str, dry_run: bool) -> Result<()> {
        if dry_run {
            tracing::info!("DRY RUN: Would uninstall {}", package);
            return Ok(().into());
        }

        let output = Command::new(&self.brew_path)
            .args(["uninstall", package])
            .output()
            .await
            .map_err(|e| CliCleanError::CommandExecutionFailed(e.to_string()))?;

        if !output.status.success() {
            return Err(CliCleanError::CommandExecutionFailed(
                String::from_utf8_lossy(&output.stderr).to_string(),
            )
            .into());
        }

        Ok(())
    }

    /// List all taps
    pub async fn list_taps(&self) -> Result<Vec<String>> {
        let output = Command::new(&self.brew_path)
            .arg("tap")
            .output()
            .await
            .map_err(|e| CliCleanError::CommandExecutionFailed(e.to_string()))?;

        if !output.status.success() {
            return Err(CliCleanError::CommandExecutionFailed(
                String::from_utf8_lossy(&output.stderr).to_string(),
            )
            .into());
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let taps: Vec<String> = stdout.lines().map(|s| s.to_string()).collect();

        Ok(taps)
    }

    /// Get packages installed from a specific tap
    pub async fn get_tap_packages(&self, tap: &str) -> Result<Vec<String>> {
        let output = Command::new(&self.brew_path)
            .args(["tap-info", "--json", tap])
            .output()
            .await
            .map_err(|e| CliCleanError::CommandExecutionFailed(e.to_string()))?;

        if !output.status.success() {
            return Ok(Vec::new().into());
        }

        let json: Value = serde_json::from_slice(&output.stdout)
            .map_err(|e| CliCleanError::BrewJsonParseError(e.to_string()))?;

        let packages: Vec<String> = json
            .as_array()
            .and_then(|arr| arr.first())
            .map(|tap_info| {
                let mut all_packages = Vec::new();

                // Add formulae
                if let Some(formulae) = tap_info["formula_names"].as_array() {
                    all_packages
                        .extend(formulae.iter().filter_map(|v| v.as_str().map(String::from)));
                }

                // Add casks
                if let Some(casks) = tap_info["cask_names"].as_array() {
                    all_packages.extend(casks.iter().filter_map(|v| v.as_str().map(String::from)));
                }

                all_packages
            })
            .unwrap_or_default();

        Ok(packages)
    }

    /// Remove a tap
    pub async fn untap(&self, tap: &str, dry_run: bool) -> Result<()> {
        if dry_run {
            tracing::info!("DRY RUN: Would untap {}", tap);
            return Ok(().into());
        }

        let output = Command::new(&self.brew_path)
            .args(["untap", tap])
            .output()
            .await
            .map_err(|e| CliCleanError::CommandExecutionFailed(e.to_string()))?;

        if !output.status.success() {
            return Err(CliCleanError::CommandExecutionFailed(
                String::from_utf8_lossy(&output.stderr).to_string(),
            )
            .into());
        }

        Ok(())
    }
}
