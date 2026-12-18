use crate::error::Result;
use crate::models::AppConfig;
use std::fs;
use std::path::PathBuf;

pub fn config_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join(".config")
        .join("xcleaner")
}

pub fn config_file_path() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn history_file_path() -> PathBuf {
    config_dir().join("history.jsonl")
}

pub fn load_config() -> AppConfig {
    let path = config_file_path();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(cfg) = toml::from_str::<AppConfig>(&content) {
            return cfg;
        }
    }
    AppConfig::default()
}

pub fn save_config(cfg: &AppConfig) -> Result<()> {
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let content = toml::to_string_pretty(cfg)?;
    fs::write(config_file_path(), content)?;
    Ok(())
}

pub fn add_whitelist_path(path: PathBuf) -> Result<AppConfig> {
    let mut cfg = load_config();
    if !cfg.whitelist_paths.contains(&path) {
        cfg.whitelist_paths.push(path);
        save_config(&cfg)?;
    }
    Ok(cfg)
}

pub fn remove_whitelist_path(path: &PathBuf) -> Result<AppConfig> {
    let mut cfg = load_config();
    cfg.whitelist_paths.retain(|p| p != path);
    save_config(&cfg)?;
    Ok(cfg)
}
