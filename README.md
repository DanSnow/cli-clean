# cli-clean

A Rust CLI tool that analyzes Homebrew-installed packages using Atuin command history to identify and remove unused packages.

## Overview

`cli-clean` helps you maintain a clean Homebrew installation by analyzing your shell command history (via Atuin) to find packages you haven't used in a specified time period. It provides an interactive interface to safely remove unused packages and automatically cleans up empty taps.

## Features

- **Smart Analysis**: Uses Atuin command history to determine actual package usage
- **Configurable Thresholds**: Set custom time periods for considering packages "unused" (default: 3 months)
- **Built-in Safety**: Includes a curated ignorelist of critical system packages (openssl, python, etc.)
- **Custom Ignorelists**: Add your own packages to ignore using gitignore-like glob patterns
- **Interactive Selection**: Choose exactly which packages to remove via a user-friendly interface
- **Dry-Run Mode**: Preview what would be removed without making any changes
- **Automatic Tap Cleanup**: Removes empty Homebrew taps after package removal
- **Parallel Analysis**: Efficiently analyzes packages with controlled concurrency
- **Progress Indication**: Real-time progress bar showing analysis status

## Prerequisites

- **Rust**: 1.70 or later
- **Homebrew**: macOS package manager
- **Atuin**: Shell history manager (https://github.com/atuinsh/atuin)

## Installation

```bash
git clone <repository-url>
cd cli-clean
cargo build --release
```

The binary will be available at `target/release/cli-clean`.

Optionally, install it to your PATH:

```bash
cargo install --path .
```

## Usage

### Basic Usage

```bash
# Analyze packages and interactively select which to remove
cli-clean

# Dry-run mode (see what would be removed without actually removing)
cli-clean --dry-run

# Enable verbose output
cli-clean --verbose

# Use a custom config file
cli-clean --config /path/to/config.toml

# Skip automatic tap cleanup
cli-clean --skip-tap-cleanup
```

### Command-Line Options

```
Options:
  -n, --dry-run              Run in dry-run mode (show what would be removed)
  -v, --verbose              Enable verbose output
  -c, --config <PATH>        Custom config file path
      --skip-tap-cleanup     Skip automatic tap cleanup
  -h, --help                 Print help
  -V, --version             Print version
```

## Configuration

Configuration is loaded from `~/.config/cli-clean/config.toml` using a layered approach:

1. Built-in defaults
2. User config file
3. Environment variables (prefixed with `CLI_CLEAN_`)

### Configuration File Example

```toml
[general]
# Number of months a package must be unused to be considered for removal
unused_threshold_months = 3

# Dry run mode (show what would be removed without actually removing)
dry_run = false

# Enable verbose logging
verbose = false

[ignorelist]
# User-defined packages that should NEVER be suggested for removal
# Supports gitignore-like glob patterns
# These are in addition to the built-in ignorelist
packages = [
    "git",
    "vim",
    "tmux",
    "python*",      # Ignore all python versions
    "*-dev",        # Ignore all -dev packages
    "node@*",       # Ignore all versioned node packages
]

[atuin]
# Path to atuin binary (auto-detected if not specified)
# binary_path = "/opt/homebrew/bin/atuin"

[homebrew]
# Path to brew binary (auto-detected if not specified)
# binary_path = "/opt/homebrew/bin/brew"

# Whether to cleanup taps after package removal
cleanup_taps = true

# Taps to never remove (even if empty)
protected_taps = [
    "homebrew/core",
    "homebrew/cask",
]
```

### Built-in Ignorelist

The following packages are never suggested for removal:

- **System Libraries**: openssl\*, ca-certificates, libressl, zlib, readline, sqlite, xz, libffi, gdbm, ncurses
- **Build Tools**: pkg-config, cmake, autoconf, automake, libtool
- **Runtimes**: python*, ruby*, node\*
- **Core**: brew

### Environment Variables

Override configuration using environment variables:

```bash
# Set unused threshold to 6 months
export CLI_CLEAN_GENERAL_UNUSED_THRESHOLD_MONTHS=6

# Enable dry-run mode
export CLI_CLEAN_GENERAL_DRY_RUN=true

# Specify custom atuin path
export CLI_CLEAN_ATUIN_BINARY_PATH=/custom/path/to/atuin
```

## How It Works

1. **Query Packages**: Retrieves all installed Homebrew packages via `brew info --json=v2 --installed`
2. **Extract Binaries**: For each package, directly crawls the filesystem (`/opt/homebrew/Cellar` or `/usr/local/Cellar`) to find installed executables (faster than running `brew list` for each package)
3. **Check History**: Queries Atuin for each binary using `atuin search -f '{time},{command}' <binary>`
4. **Analyze Usage**: Determines the most recent usage across all binaries for each package
5. **Apply Filters**: Excludes packages matching ignorelist patterns
6. **Categorize**: Sorts packages into unused, used, and ignored based on the threshold
7. **Interactive Selection**: Presents unused packages for user selection
8. **Safe Removal**: Uninstalls selected packages via `brew uninstall`
9. **Tap Cleanup**: Removes empty taps (excluding protected taps)

## Performance

The tool uses controlled concurrency to balance performance and system resources:

- **Package Analysis**: 4-16 concurrent packages (based on CPU cores)
- **Binary Queries**: Up to 4 binaries per package analyzed concurrently
- **Progress Tracking**: Real-time progress bar with elapsed time and current package

This prevents zombie processes and excessive CPU usage while maintaining good performance.

## Examples

### Basic Workflow

```bash
$ cli-clean

Verifying dependencies...
✓ Dependencies verified

Querying installed Homebrew packages...
Found 127 installed packages

Analyzing command history with Atuin...
(This may take a moment for large package lists)

[00:01:23] ████████████████████████████████████████ 127/127 Analysis complete

Summary:
  Unused packages: 23
  Used packages: 89
  Ignored packages: 15
  Threshold: 3 months

Select packages to uninstall (Space to select, Enter to confirm):
❯ ◯ bat (last used: 2023-08-15)
  ◯ ripgrep (last used: 2023-07-20)
  ◯ jq (last used: Never used)

...
```

### Dry-Run Mode

```bash
$ cli-clean --dry-run

Running in DRY-RUN mode

...

DRY-RUN: Would uninstall bat
DRY-RUN: Would uninstall jq
DRY-RUN: Would untap custom/tap
```

## Troubleshooting

### Atuin Not Found

```
Error: Atuin is not installed or not found in PATH
```

**Solution**: Install Atuin from https://github.com/atuinsh/atuin or specify the path in config:

```toml
[atuin]
binary_path = "/custom/path/to/atuin"
```

### Homebrew Not Found

```
Error: Homebrew is not installed or not found in PATH
```

**Solution**: Install Homebrew from https://brew.sh or specify the path in config:

```toml
[homebrew]
binary_path = "/custom/path/to/brew"
```

### Empty Atuin History

If you have a new Atuin installation with no history, the tool may suggest removing all packages. Use the ignorelist to protect important packages or wait until you've built up some command history.

## Development

### Build

```bash
cargo build
```

### Run Tests

```bash
cargo test
```

### Run with Logging

```bash
RUST_LOG=debug cargo run -- --verbose
```

## Architecture

The project is organized into modules:

- **main.rs**: CLI orchestration and main flow
- **config.rs**: Configuration loading with figment (layered TOML/env)
- **types.rs**: Core data structures
- **error.rs**: Error types using thiserror + rootcause
- **brew.rs**: Homebrew integration
- **atuin.rs**: Atuin command history queries
- **ignorelist.rs**: Pattern matching for package filtering
- **analysis.rs**: Usage analysis with parallel processing
- **ui.rs**: Interactive terminal UI with inquire

## Dependencies

- **clap**: CLI argument parsing
- **figment**: Layered configuration management
- **jiff**: Date/time handling
- **tokio**: Async runtime
- **inquire**: Interactive prompts
- **indicatif**: Progress bars
- **globset**: Glob pattern matching
- **colored**: Terminal colors
- **thiserror** + **rootcause**: Error handling

## License

MIT

## Contributing

Contributions are welcome! Please feel free to submit issues or pull requests.
