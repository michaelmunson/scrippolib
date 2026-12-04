//! bloat settings, stored as `key=value` lines in `$SCRIPPO_HOME/bloat.config`
//! (override the path with `BLOAT_CONFIG`).
use anyhow::{Context, Result, bail};
use scriptopotamus::paths;
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_REGISTRY: &str = "https://github.com/michaelmunson/bloat-registry";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub registry: String,
    /// Command that opens a file for editing; empty means detect one.
    pub editor: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            registry: DEFAULT_REGISTRY.to_string(),
            editor: String::new(),
        }
    }
}

pub fn config_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("BLOAT_CONFIG") {
        return Ok(PathBuf::from(path));
    }
    Ok(paths::scrippo_home()?.join("bloat.config"))
}

impl Config {
    pub fn load() -> Result<Self> {
        let mut path = config_path()?;
        let mut config = Self::default();
        if !path.exists() && std::env::var_os("BLOAT_CONFIG").is_none() {
            path = match std::env::var_os("SCRIPPOLIB_CONFIG") {
                Some(path) => PathBuf::from(path),
                None => path.with_file_name("scrippolib.config"),
            };
        }
        if !path.exists() {
            return Ok(config);
        }
        let text = fs::read_to_string(&path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        for (index, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .with_context(|| format!("{}:{}: expected key=value", path.display(), index + 1))?;
            config.set(key.trim(), value.trim())?;
        }
        Ok(config)
    }

    pub fn save(&self) -> Result<PathBuf> {
        let path = config_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        fs::write(&path, self.display())
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(path)
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<()> {
        match key {
            "registry" => {
                if value.is_empty() || value.contains(['\n', '\r']) {
                    bail!("registry must be a single-line URL or directory");
                }
                if value.starts_with('-') {
                    bail!("registry must not start with '-'");
                }
                self.registry = value.to_string();
            }
            "editor" => {
                if value.contains(['\n', '\r']) {
                    bail!("editor must be a single-line command");
                }
                self.editor = value.to_string();
            }
            _ => bail!("unknown config key '{key}' (expected registry or editor)"),
        }
        Ok(())
    }

    pub fn display(&self) -> String {
        format!("registry={}\neditor={}\n", self.registry, self.editor)
    }
}

/// Apply `key=value` pairs and save. With no pairs, print the current settings.
pub fn apply_configure(pairs: &[String]) -> Result<()> {
    let mut config = Config::load()?;
    if pairs.is_empty() {
        print!("{}", config.display());
        return Ok(());
    }
    for pair in pairs {
        let (key, value) = pair
            .split_once('=')
            .with_context(|| format!("expected key=value, got '{pair}'"))?;
        config.set(key.trim(), value.trim())?;
    }
    let path = config.save()?;
    println!("updated {}", path.display());
    print!("{}", config.display());
    Ok(())
}
