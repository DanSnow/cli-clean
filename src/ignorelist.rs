use crate::error::{CliCleanError, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};

pub const BUILT_IN_IGNORELIST: &[&str] = &[
    // Core system libraries
    "openssl*", // openssl, openssl@1.1, openssl@3
    "ca-certificates",
    "libressl",
    // Common dependencies
    "zlib",
    "readline",
    "sqlite",
    "xz",
    "libffi",
    "gdbm",
    "ncurses",
    // Build tools (often used indirectly)
    "pkg-config",
    "cmake",
    "autoconf",
    "automake",
    "libtool",
    // Runtimes - use patterns for versioned packages
    "python*", // python@3, python@3.11, python@3.12
    "ruby*",
    "node*",
    "llvm*",
    "zoxide",
    "atuin",
    // Homebrew itself
    "brew",
];

/// Build a GlobSet from ignorelist patterns
pub fn build_ignorelist_matcher(user_patterns: &[String]) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();

    // Add built-in patterns
    for pattern in BUILT_IN_IGNORELIST {
        builder
            .add(Glob::new(pattern).map_err(|e| CliCleanError::GlobPatternError(e.to_string()))?);
    }

    // Add user patterns
    for pattern in user_patterns {
        builder
            .add(Glob::new(pattern).map_err(|e| CliCleanError::GlobPatternError(e.to_string()))?);
    }

    Ok(builder
        .build()
        .map_err(|e| CliCleanError::GlobPatternError(e.to_string()))?)
}

/// Check if a package matches any ignorelist pattern
pub fn is_ignored(package: &str, matcher: &GlobSet) -> bool {
    matcher.is_match(package)
}
