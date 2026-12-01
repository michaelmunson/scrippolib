//! `scrippolib edit` and `delete`: the files the user writes, such as the ones
//! `scrippolib new` creates. Installed files are left to `update` and `uninstall`.
use crate::store::{self, INSTALLED_DIR};
use anyhow::{Context, Result, bail};
use scriptopotamus::paths;
use std::fs;
use std::path::{Path, PathBuf};

/// The files called `name` in the scope: `<name>.scrippo` in the project's `.scrippo/lib` and
/// the current directory, or in the global `lib` and the older `scripts`. Never empty on
/// success.
pub fn find(global: bool, name: &str) -> Result<Vec<PathBuf>> {
    let stem = paths::validate_name(name)?;
    let dirs = if global {
        paths::global_search_dirs()
    } else {
        let cwd = std::env::current_dir().context("failed to get current directory")?;
        paths::local_lib_dir(&cwd)
            .into_iter()
            .chain([cwd])
            .collect()
    };

    let mut found = Vec::new();
    let mut installed = false;
    for dir in dirs {
        let path = dir.join(format!("{stem}.scrippo"));
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        // The current directory may be the project lib itself.
        if meta.is_dir() || found.contains(&path) {
            continue;
        }
        if is_install_link(&path) {
            installed = true;
            continue;
        }
        found.push(path);
    }

    if found.is_empty() {
        // Older installs may have only a `<name>.bash`, so also consult the manifests.
        if installed || !store::find(global, &stem)?.is_empty() {
            let flag = if global { " -g" } else { "" };
            bail!(
                "'{stem}' was installed by scrippolib (use `scrippolib update {stem}{flag}` or `scrippolib uninstall {stem}{flag}`)"
            );
        }
        let scope = if global { "globally" } else { "here" };
        bail!("no file named '{stem}.scrippo' {scope}");
    }
    Ok(found)
}

/// Whether `path` is the public link of an installed file.
fn is_install_link(path: &Path) -> bool {
    fs::read_link(path).is_ok_and(|target| {
        target
            .components()
            .any(|part| part.as_os_str() == INSTALLED_DIR)
    })
}
