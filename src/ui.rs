use crate::error::{CliCleanError, Result};
use crate::types::PackageUsage;
use colored::*;
use inquire::{Confirm, MultiSelect};

pub fn select_packages_for_removal(unused_packages: &[PackageUsage]) -> Result<Vec<String>> {
    if unused_packages.is_empty() {
        println!("{}", "No unused packages found!".green().bold());
        return Ok(Vec::new());
    }

    println!("\n{}", "Unused packages found:".yellow().bold());
    println!();

    // Format options with last used date
    let options: Vec<String> = unused_packages
        .iter()
        .map(|usage| {
            let last_used_str = match &usage.last_used {
                Some(date) => date.strftime("%Y-%m-%d").to_string(),
                None => "Never used".to_string(),
            };

            let binaries_str = if usage.package.binaries.is_empty() {
                String::new()
            } else {
                format!(" [{}]", usage.package.binaries.join(", "))
            };

            format!(
                "{:<30} (last used: {:<15}){}",
                usage.package.name, last_used_str, binaries_str
            )
        })
        .collect();

    // Multi-select interface
    let selected = MultiSelect::new(
        "Select packages to uninstall (Space to select, Enter to confirm):",
        options,
    )
    .with_formatter(&|selected| {
        // Show only package names (first word of each option) after selection
        selected
            .iter()
            .filter_map(|opt| opt.value.split_whitespace().next())
            .collect::<Vec<_>>()
            .join(", ")
    })
    .prompt()
    .map_err(|_| CliCleanError::UserCancelled)?;

    if selected.is_empty() {
        return Ok(Vec::new());
    }

    // Extract package names from selected options
    let package_names: Vec<String> = selected
        .iter()
        .filter_map(|opt| opt.split_whitespace().next().map(String::from))
        .collect();

    // Confirmation
    let confirm = Confirm::new(&format!(
        "Are you sure you want to uninstall {} package{}?",
        package_names.len(),
        if package_names.len() == 1 { "" } else { "s" }
    ))
    .with_default(false)
    .prompt()
    .map_err(|_| CliCleanError::UserCancelled)?;

    if !confirm {
        return Ok(Vec::new());
    }

    Ok(package_names)
}

pub fn print_summary(
    unused_count: usize,
    used_count: usize,
    ignored_count: usize,
    threshold_months: u32,
) {
    println!();
    println!("{}", "Analysis Summary:".cyan().bold());
    println!(
        "  {} unused packages (not used in {} months)",
        unused_count.to_string().yellow(),
        threshold_months
    );
    println!(
        "  {} actively used packages",
        used_count.to_string().green()
    );
    println!(
        "  {} ignored packages (in ignorelist)",
        ignored_count.to_string().blue()
    );
    println!();
}
