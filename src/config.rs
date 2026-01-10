use crate::error::{CliCleanError, Result};
use crate::types::Config;
use figment::{
    providers::{Env, Format, Toml},
    Figment,
};
use std::path::PathBuf;
use xdg::BaseDirectories;

pub fn load_config(custom_path: Option<&str>) -> Result<Config> {
    let xdg_dirs = BaseDirectories::with_prefix("cli-clean")
        .map_err(|e| CliCleanError::XdgError(e))?;

    let config_path = if let Some(path) = custom_path {
        PathBuf::from(path)
    } else {
        xdg_dirs
            .find_config_file("config.toml")
            .unwrap_or_else(|| xdg_dirs.get_config_home().join("config.toml"))
    };

    let mut figment = Figment::new()
        // Start with defaults embedded in the binary
        .merge(Toml::string(include_str!("../defaults.toml")));

    // Layer user config file if it exists
    if config_path.exists() {
        figment = figment.merge(Toml::file(&config_path));
    }

    // Layer environment variables (CLI_CLEAN_*)
    figment = figment.merge(Env::prefixed("CLI_CLEAN_").split("_"));

    let config: Config = figment
        .extract()
        .map_err(|e| CliCleanError::ConfigParseError(e.to_string()))?;

    Ok(config)
}
