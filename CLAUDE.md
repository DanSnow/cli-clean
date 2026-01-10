# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

`cli-clean` is a Rust CLI tool that identifies unused Homebrew packages by analyzing shell command history via Atuin. It uses parallel async processing to efficiently analyze package usage and provides an interactive UI for safe removal.

## Build and Development Commands

```bash
# Build the project
cargo build

# Build for release
cargo build --release

# Run tests
cargo test

# Run the CLI (with verbose logging)
RUST_LOG=debug cargo run -- --verbose

# Run with dry-run mode
cargo run -- --dry-run

# Check for compilation errors
cargo check
```

## Architecture Overview

### Core Data Flow

1. **Configuration Loading** ([config.rs](src/config.rs)): Layered config system using figment
   - Built-in defaults from [defaults.toml](defaults.toml)
   - User config from `~/.config/cli-clean/config.toml`
   - Environment variables with `CLI_CLEAN_` prefix
   - CLI arguments override all

2. **Package Discovery** ([brew.rs](src/brew.rs)): Homebrew integration
   - Queries packages via `brew info --json=v2 --installed`
   - **Performance optimization**: Uses direct filesystem crawling of `/opt/homebrew/Cellar` and `/usr/local/Cellar` instead of `brew list` for getting package binaries
   - Supports both Apple Silicon (`/opt/homebrew`) and Intel (`/usr/local`) paths

3. **Parallel Analysis** ([analysis.rs](src/analysis.rs)): Multi-level concurrency
   - Package-level: 4-16 concurrent (based on CPU cores)
   - Binary-level: 4 concurrent queries per package using tokio::sync::Semaphore
   - Prevents zombie processes and excessive resource usage

4. **Usage Detection** ([atuin.rs](src/atuin.rs)): Command history queries
   - Queries Atuin: `atuin search -f '{time},{command}' <binary>`
   - Extracts binary name from commands (handles absolute paths)
   - Parses various timestamp formats (RFC 3339, Unix seconds, custom formats)

5. **Filtering** ([ignorelist.rs](src/ignorelist.rs)): Pattern-based exclusions
   - Built-in patterns for critical packages (openssl*, python*, ruby*, node*, etc.)
   - User-defined glob patterns from config
   - Uses globset crate for efficient pattern matching

6. **Interactive UI** ([ui.rs](src/ui.rs)): Terminal interface
   - Package selection using inquire crate
   - Progress bars with indicatif
   - Colored output with colored crate

### Key Data Structures ([types.rs](src/types.rs))

- **BrewPackage**: Package metadata including name, version, tap, dependencies, binaries
- **PackageUsage**: Combines package with usage analysis (last_used timestamp, usage_count, ignore status)
- **AnalysisResult**: Categorized packages (unused, used, ignored) with threshold date
- **Config**: Nested configuration structure with sections for general, ignorelist, atuin, homebrew

### Error Handling

- Uses thiserror for error definitions ([error.rs](src/error.rs))
- Wrapped in rootcause::Report for better error context
- Error types: AtuinNotFound, HomebrewNotFound, CommandExecutionFailed, ConfigParseError, etc.
- **Resilient uninstall**: Failures during package uninstall are collected and reported at the end, allowing the process to continue

## Important Implementation Details

### Concurrency Control

The analysis phase uses a two-level semaphore system to prevent overwhelming the system:
- Outer semaphore: Limits total concurrent package analysis (4-16 based on CPU cores)
- Inner semaphore: Limits binary queries per package (max 4)
- Uses `futures::stream` with `buffer_unordered` for parallel execution

### Filesystem Crawling (Performance Optimization)

Instead of executing `brew list <package>` for each package (slow), the code directly reads:
- `/opt/homebrew/Cellar/<package>/<version>/bin/` (Apple Silicon)
- `/usr/local/Cellar/<package>/<version>/bin/` (Intel Mac)

This requires the `tokio` "fs" feature to be enabled in Cargo.toml.

### Binary Extraction

When querying Atuin, the code extracts the actual binary name from commands:
- Handles absolute paths: `/usr/bin/git status` → `git`
- Handles regular commands: `git status` → `git`
- Ensures only exact binary matches are counted (not substring matches)

### Tap Cleanup

After uninstalling packages, the tool checks for empty taps and removes them:
- Protected taps (from config) are never removed
- Default protected: `homebrew/core`, `homebrew/cask`
- Queries tap packages via `brew tap-info --json <tap>`

### Error Recovery

Recent changes ensure robustness:
- Package uninstall failures are collected in a `Vec<(String, String)>`
- Process continues even if some packages fail to uninstall
- Summary report shows succeeded vs failed counts at the end
- Tap cleanup runs even if some uninstalls failed

## Configuration System

Uses figment for layered configuration with this precedence (highest to lowest):
1. Environment variables: `CLI_CLEAN_GENERAL_DRY_RUN=true`
2. User config file: `~/.config/cli-clean/config.toml`
3. Built-in defaults: [defaults.toml](defaults.toml)

CLI arguments (`--dry-run`, `--verbose`, `--config`) override the configuration system.

## Dependencies of Note

- **tokio**: Async runtime with features: process, rt-multi-thread, macros, sync, fs
- **jiff**: Modern date/time handling (used for threshold calculations)
- **figment**: Layered configuration (TOML + env)
- **inquire**: Interactive prompts
- **indicatif**: Progress bars
- **globset**: Efficient glob pattern matching
- **rootcause**: Enhanced error reporting

## Testing

Tests are minimal but present in [atuin.rs](src/atuin.rs) for binary name extraction logic.

Run tests with: `cargo test`
