use crate::atuin::AtuinClient;
use crate::brew::BrewClient;
use crate::error::Result;
use crate::ignorelist::{build_ignorelist_matcher, is_ignored};
use crate::types::{AnalysisResult, BrewPackage, Config, PackageUsage};
use futures::stream::{self, StreamExt};
use indicatif::{ProgressBar, ProgressStyle};
use jiff::{Span, Zoned};
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::Semaphore;

/// Build a set of package names that are dependencies of other packages
fn build_dependency_set(packages: &[BrewPackage]) -> HashSet<String> {
    let mut dependency_set = HashSet::new();

    for package in packages {
        for dep in &package.dependencies {
            dependency_set.insert(dep.clone());
        }
    }

    dependency_set
}

pub async fn analyze_packages(
    packages: Vec<BrewPackage>,
    config: &Config,
    brew_client: &BrewClient,
    atuin_client: &AtuinClient,
) -> Result<AnalysisResult> {
    // Build ignorelist matcher from patterns
    let ignorelist_matcher = build_ignorelist_matcher(&config.ignorelist.packages)?;

    // Filter for leaf packages if configured
    let packages_to_analyze = if config.general.leaves_only {
        let dependency_set = build_dependency_set(&packages);
        let leaf_count = packages
            .iter()
            .filter(|p| !dependency_set.contains(&p.name))
            .count();
        tracing::debug!(
            "Filtering for leaf packages only: {} total packages, {} are dependencies, {} are leaves",
            packages.len(),
            dependency_set.len(),
            leaf_count
        );
        packages
            .into_iter()
            .filter(|p| !dependency_set.contains(&p.name))
            .collect()
    } else {
        packages
    };

    // Calculate threshold date
    let now = Zoned::now();
    let threshold_span = Span::new().days((config.general.unused_threshold_months * 30) as i64);
    let threshold_date = now.checked_sub(threshold_span).map_err(|e| {
        crate::error::CliCleanError::ConfigParseError(format!(
            "Invalid threshold configuration: {}",
            e
        ))
    })?;

    // Limit concurrency to avoid overwhelming the system
    // Use available parallelism from standard library
    let max_concurrent = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .max(4)
        .min(16);
    let semaphore = Arc::new(Semaphore::new(max_concurrent));

    // Create progress bar
    let total_packages = packages_to_analyze.len();
    let pb = ProgressBar::new(total_packages as u64);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos}/{len} {msg}")
            .unwrap()
            .progress_chars("█▓▒░ "),
    );

    // Analyze packages with controlled concurrency
    let package_usages: Vec<PackageUsage> = stream::iter(packages_to_analyze)
        .map(|mut package| {
            let sem = semaphore.clone();
            let ignorelist_matcher = &ignorelist_matcher;
            let pb = pb.clone();

            async move {
                // Acquire semaphore permit to limit concurrency
                let _permit = sem.acquire().await.unwrap();

                // Update progress bar with current package
                pb.set_message(format!("Analyzing {}", package.name));

                // Get binaries for this package
                let binaries = brew_client.get_package_binaries(&package.name).await?;
                package.binaries = binaries.clone();

                // Skip packages without binaries - they can't be tracked via command history
                if binaries.is_empty() {
                    tracing::debug!("Skipping package {} (no binaries found)", package.name);
                    pb.inc(1);
                    return Ok::<
                        Option<PackageUsage>,
                        rootcause::Report<crate::error::CliCleanError>,
                    >(None);
                }

                // Check if package is ignored
                let is_pkg_ignored = is_ignored(&package.name, ignorelist_matcher);
                let ignore_reason = if is_pkg_ignored {
                    Some("matched ignorelist pattern".to_string())
                } else {
                    None
                };

                // Query Atuin for usage of each binary with limited concurrency
                let mut most_recent_use: Option<Zoned> = None;
                let mut total_usage_count = 0;

                if !is_pkg_ignored {
                    // Query binaries with controlled concurrency (limit to 4 per package)
                    let binary_semaphore = Arc::new(Semaphore::new(4));

                    let results: Vec<_> = stream::iter(binaries.clone())
                        .map(|binary| {
                            let bin_sem = binary_semaphore.clone();
                            async move {
                                let _permit = bin_sem.acquire().await.unwrap();
                                atuin_client.query_command_usage(&binary).await
                            }
                        })
                        .buffer_unordered(4)
                        .collect()
                        .await;

                    for (i, result) in results.iter().enumerate() {
                        let binary_name = &binaries[i];
                        if let Ok(Some((last_used, count))) = result {
                            tracing::debug!(
                                "Package {}: binary '{}' usage found - last_used: {}, count: {}",
                                package.name,
                                binary_name,
                                last_used,
                                count
                            );
                            total_usage_count += count;

                            if Some(last_used) > most_recent_use.as_ref() {
                                most_recent_use = Some(last_used.clone());
                            }
                        } else {
                            tracing::debug!(
                                "Package {}: binary '{}' - no usage found in Atuin history",
                                package.name,
                                binary_name
                            );
                        }
                    }
                }

                // Increment progress bar
                pb.inc(1);

                Ok::<Option<PackageUsage>, rootcause::Report<crate::error::CliCleanError>>(Some(
                    PackageUsage {
                        package,
                        last_used: most_recent_use,
                        usage_count: total_usage_count,
                        is_ignored: is_pkg_ignored,
                        ignore_reason,
                    },
                ))
            }
        })
        .buffer_unordered(max_concurrent)
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .collect::<Result<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();

    // Finish progress bar
    pb.finish_with_message("Analysis complete");

    // Categorize packages
    let mut unused = Vec::new();
    let mut used = Vec::new();
    let mut ignored = Vec::new();

    for usage in package_usages {
        if usage.is_ignored {
            ignored.push(usage);
        } else if usage.last_used.is_none() || usage.last_used.as_ref().unwrap() < &threshold_date {
            unused.push(usage);
        } else {
            used.push(usage);
        }
    }

    // Sort unused by last_used (oldest first, never-used at the end)
    unused.sort_by(|a, b| match (&a.last_used, &b.last_used) {
        (Some(a_time), Some(b_time)) => a_time.cmp(b_time),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.package.name.cmp(&b.package.name),
    });

    Ok(AnalysisResult {
        unused_packages: unused,
        used_packages: used,
        ignored_packages: ignored,
        threshold_date,
    })
}
