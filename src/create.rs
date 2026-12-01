//! `scrippolib new`: create a scrippo file.
use anyhow::{Context, Result, bail};
use scriptopotamus::paths;
use std::path::PathBuf;

/// Create `<name>.scrippo` in the project's `.scrippo/lib` (or the global lib), where it can
/// be run and imported by name.
pub fn create(global: bool, name: &str) -> Result<PathBuf> {
    let stem = paths::validate_name(name)?;
    let file = format!("{stem}.scrippo");
    let path = crate::store::location(global)?.destination.join(&file);

    // A new global file would silently take over from one in the older directory.
    let older = if global {
        Some(paths::legacy_scripts_dir()?.join(&file))
    } else {
        None
    };
    if let Some(existing) = [Some(&path), older.as_ref()]
        .into_iter()
        .flatten()
        .find(|candidate| candidate.exists())
    {
        bail!("already exists: {}", existing.display());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }

    let body = format!(
        "#! /usr/bin/env scrippo\n@info\n  --name {stem}\n  --version 0.1.0\n  --description \"What {stem} does\"\n\n.()\n  -> \"root command\"\n"
    );
    std::fs::write(&path, body).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(path)
}
