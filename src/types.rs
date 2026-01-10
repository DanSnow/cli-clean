use jiff::Zoned;
use serde::{Deserialize, Serialize};

/// Homebrew package with metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrewPackage {
    pub name: String,
    pub full_name: String,
    pub tap: String,
    pub version: String,
    pub binaries: Vec<String>,
    pub dependencies: Vec<String>,
    pub installed_as_dependency: bool,
}

/// Usage information for a package
#[derive(Debug, Clone)]
pub struct PackageUsage {
    pub package: BrewPackage,
    pub last_used: Option<Zoned>,
    pub usage_count: usize,
    pub is_ignored: bool,
    pub ignore_reason: Option<String>, // "built-in" or "user-configured"
}

/// Analysis result
#[derive(Debug)]
pub struct AnalysisResult {
    pub unused_packages: Vec<PackageUsage>,
    pub used_packages: Vec<PackageUsage>,
    pub ignored_packages: Vec<PackageUsage>,
    pub threshold_date: Zoned,
}

/// Configuration structure
#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub general: GeneralConfig,
    #[serde(default)]
    pub ignorelist: IgnorelistConfig,
    #[serde(default)]
    pub atuin: AtuinConfig,
    #[serde(default)]
    pub homebrew: HomebrewConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GeneralConfig {
    #[serde(default = "default_threshold")]
    pub unused_threshold_months: u32,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub verbose: bool,
    #[serde(default = "default_leaves_only")]
    pub leaves_only: bool,
}

fn default_threshold() -> u32 {
    3
}

fn default_leaves_only() -> bool {
    true
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            unused_threshold_months: 3,
            dry_run: false,
            verbose: false,
            leaves_only: true,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct IgnorelistConfig {
    #[serde(default)]
    pub packages: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AtuinConfig {
    pub binary_path: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct HomebrewConfig {
    pub binary_path: Option<String>,
    #[serde(default = "default_cleanup_taps")]
    pub cleanup_taps: bool,
    #[serde(default)]
    pub protected_taps: Vec<String>,
}

fn default_cleanup_taps() -> bool {
    true
}
