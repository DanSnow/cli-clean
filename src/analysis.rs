use crate::atuin::AtuinClient;
use crate::brew::BrewClient;
use crate::error::Result;
use crate::ignorelist::{build_ignorelist_matcher, is_ignored};
use crate::types::{AnalysisResult, BrewPackage, Config, PackageUsage};
use jiff::{Span, Zoned};

pub async fn analyze_packages(
    packages: Vec<BrewPackage>,
    config: &Config,
    brew_client: &BrewClient,
    atuin_client: &AtuinClient,
) -> Result<AnalysisResult> {
    // Build ignorelist matcher from patterns
    let ignorelist_matcher = build_ignorelist_matcher(&config.ignorelist.packages)?;

    // Calculate threshold date
    let now = Zoned::now();
    let threshold_span = Span::new().days((config.general.unused_threshold_months * 30) as i64);
    let threshold_date = now.checked_sub(threshold_span).map_err(|e| {
        crate::error::CliCleanError::ConfigParseError(format!(
            "Invalid threshold configuration: {}",
            e
        ))
    })?;

    let mut package_usages = Vec::new();

    for mut package in packages {
        // Get binaries for this package
        let binaries = brew_client.get_package_binaries(&package.name).await?;
        package.binaries = binaries.clone();

        // Check if package is ignored
        let is_pkg_ignored = is_ignored(&package.name, &ignorelist_matcher);
        let ignore_reason = if is_pkg_ignored {
            Some("matched ignorelist pattern".to_string())
        } else {
            None
        };

        // Query Atuin for usage of each binary
        let mut most_recent_use: Option<Zoned> = None;
        let mut total_usage_count = 0;

        if !is_pkg_ignored {
            for binary in &binaries {
                if let Some((last_used, count)) = atuin_client.query_command_usage(binary).await? {
                    total_usage_count += count;

                    if Some(&last_used) > most_recent_use.as_ref() {
                        most_recent_use = Some(last_used);
                    }
                }
            }
        }

        package_usages.push(PackageUsage {
            package,
            last_used: most_recent_use,
            usage_count: total_usage_count,
            is_ignored: is_pkg_ignored,
            ignore_reason,
        });
    }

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
