mod analysis;
mod atuin;
mod brew;
mod config;
mod error;
mod ignorelist;
mod types;
mod ui;

use analysis::analyze_packages;
use atuin::AtuinClient;
use brew::BrewClient;
use clap::Parser;
use colored::*;
use config::load_config;
use error::Result;
use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Run in dry-run mode (show what would be removed without actually removing)
    #[arg(short = 'n', long)]
    dry_run: bool,

    /// Enable verbose output (sets log level to debug)
    #[arg(short, long)]
    verbose: bool,

    /// Custom config file path
    #[arg(short, long)]
    config: Option<String>,

    /// Skip tap cleanup
    #[arg(long)]
    skip_tap_cleanup: bool,

    /// Include all packages (not just leaves). By default, only leaf packages (packages that aren't dependencies of other packages) are considered
    #[arg(long)]
    include_all: bool,

    /// Log level (trace, debug, info, warn, error)
    #[arg(long, value_name = "LEVEL")]
    log_level: Option<String>,

    /// Write logs to file
    #[arg(long, value_name = "FILE")]
    log_file: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    // Initialize logging
    // Priority: --log-level > RUST_LOG env var > --verbose flag > default (info)
    let filter = if let Some(level) = &args.log_level {
        EnvFilter::try_new(level)
            .expect("Invalid log level. Valid levels: trace, debug, info, warn, error")
    } else {
        EnvFilter::try_from_default_env()
            .or_else(|_| {
                if args.verbose {
                    EnvFilter::try_new("debug")
                } else {
                    EnvFilter::try_new("info")
                }
            })
            .unwrap()
    };

    // Setup logging with optional file output
    if let Some(log_file_path) = &args.log_file {
        // Log to both console and file
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_file_path)
            .expect("Failed to open log file");

        let file_layer = fmt::layer()
            .with_writer(std::sync::Arc::new(file))
            .with_ansi(false)
            .with_target(true);

        let console_layer = fmt::layer()
            .with_writer(std::io::stdout)
            .with_target(false)
            .without_time();

        tracing_subscriber::registry()
            .with(filter)
            .with(file_layer)
            .with(console_layer)
            .init();
    } else {
        // Log to console only
        fmt()
            .with_env_filter(filter)
            .with_target(false)
            .without_time()
            .init();
    }

    // Load configuration
    let mut config_result = load_config(args.config.as_deref())?;

    // CLI args override config
    if args.dry_run {
        config_result.general.dry_run = true;
    }
    if args.verbose {
        config_result.general.verbose = true;
    }
    if args.include_all {
        config_result.general.leaves_only = false;
    }

    if config_result.general.dry_run {
        println!("{}", "Running in DRY-RUN mode".yellow().bold());
        println!();
    }

    // Initialize clients
    let brew_client = BrewClient::new(config_result.homebrew.binary_path.clone())?;
    let atuin_client = AtuinClient::new(config_result.atuin.binary_path.clone())?;

    // Verify dependencies are installed
    println!("Verifying dependencies...");
    brew_client.verify_installed().await?;
    atuin_client.verify_installed().await?;
    println!("{}", "✓ Dependencies verified".green());
    println!();

    // Query Homebrew packages
    println!("Querying installed Homebrew packages...");
    let packages = brew_client.list_installed_packages().await?;
    println!("Found {} installed packages", packages.len());
    println!();

    // Analyze usage via Atuin
    println!("Analyzing command history with Atuin...");
    println!("(This may take a moment for large package lists)");
    println!();

    let analysis = analyze_packages(
        packages,
        &config_result,
        &brew_client,
        &atuin_client,
    )
    .await?;

    // Display summary
    ui::print_summary(
        analysis.unused_packages.len(),
        analysis.used_packages.len(),
        analysis.ignored_packages.len(),
        config_result.general.unused_threshold_months,
    );

    if analysis.unused_packages.is_empty() {
        println!("{}", "No unused packages to clean up!".green().bold());
        return Ok(());
    }

    // Interactive selection
    let selected = ui::select_packages_for_removal(&analysis.unused_packages)?;

    if selected.is_empty() {
        println!("No packages selected for removal.");
        return Ok(());
    }

    // Uninstall packages
    println!();
    let mut failed_packages = Vec::new();

    for package in &selected {
        if config_result.general.dry_run {
            println!("{} {}", "DRY-RUN: Would uninstall".yellow(), package);
        } else {
            println!("{} {}", "Uninstalling".cyan(), package);
            match brew_client
                .uninstall_package(package, config_result.general.dry_run)
                .await
            {
                Ok(_) => {
                    println!("{} {}", "✓ Uninstalled".green(), package);
                }
                Err(e) => {
                    println!("{} {} - {}", "✗ Failed to uninstall".red(), package, e);
                    failed_packages.push((package.clone(), e.to_string()));
                }
            }
        }
    }

    // Tap cleanup
    if config_result.homebrew.cleanup_taps && !args.skip_tap_cleanup {
        println!();
        println!("Checking for empty taps...");

        let taps = brew_client.list_taps().await?;
        let mut cleaned_taps = 0;

        for tap in taps {
            // Skip protected taps
            if config_result.homebrew.protected_taps.contains(&tap) {
                continue;
            }

            // Check if tap has any packages
            let tap_packages = brew_client.get_tap_packages(&tap).await?;

            if tap_packages.is_empty() {
                if config_result.general.dry_run {
                    println!("{} {}", "DRY-RUN: Would untap".yellow(), tap);
                } else {
                    println!("{} {}", "Removing empty tap".cyan(), tap);
                    brew_client
                        .untap(&tap, config_result.general.dry_run)
                        .await?;
                    println!("{} {}", "✓ Removed tap".green(), tap);
                }
                cleaned_taps += 1;
            }
        }

        if cleaned_taps == 0 {
            println!("{}", "No empty taps found".green());
        }
    }

    // Report failures if any
    if !failed_packages.is_empty() {
        println!();
        println!("{}", "Failed to uninstall the following packages:".red().bold());
        for (package, error) in &failed_packages {
            println!("  {} - {}", package.red(), error);
        }
        println!();
        println!(
            "{}",
            format!(
                "Summary: {} succeeded, {} failed",
                selected.len() - failed_packages.len(),
                failed_packages.len()
            )
            .yellow()
        );
    }

    println!();
    println!("{}", "Done!".green().bold());

    Ok(())
}










