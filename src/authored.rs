//! `scrippolib edit` and `delete`: the package and script files the user writes, such as the
//! ones `scrippolib new` creates. Installed entries are left to `update` and `uninstall`.
use crate::kind_name;
use crate::store::{self, INSTALLED_DIR};
use anyhow::{Context, Result, bail};
use scriptopotamus::paths::{self, NewKind};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Authored {
    pub kind: NewKind,
    pub path: PathBuf,
}

/// The files called `name` in the scope: `<name>.scrippo` in the project's `.scrippo/lib` and
/// the current directory, or in the global `lib` and `scripts`. Never empty on success.
pub fn find(global: bool, name: &str) -> Result<Vec<Authored>> {
    let stem = paths::validate_name(name)?;
    let (packages, scripts) = if global {
        (Some(paths::global_lib_dir()?), paths::global_scripts_dir()?)
    } else {
        let cwd = std::env::current_dir().context("failed to get current directory")?;
        let packages = paths::find_project_scrippo_dir(&cwd).map(|root| root.join("lib"));
        (packages, cwd)
    };

    let mut found = Vec::new();
    let mut installed = false;
    let candidates = packages
        .map(|dir| (NewKind::Package, dir))
        .into_iter()
        .chain([(NewKind::Script, scripts)]);
    for (kind, dir) in candidates {
        let path = dir.join(format!("{stem}.scrippo"));
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            continue;
        }
        if is_install_link(&path) {
            installed = true;
            continue;
        }
        found.push(Authored { kind, path });
    }

    if found.is_empty() {
        // An installed package has only a `<name>.bash`, so also consult the manifests.
        if installed || !store::find(global, &stem)?.is_empty() {
            let flag = if global { " -g" } else { "" };
            bail!(
                "'{stem}' was installed by scrippolib (use `scrippolib update {stem}{flag}` or `scrippolib uninstall {stem}{flag}`)"
            );
        }
        let scope = if global { "globally" } else { "here" };
        bail!("no package or script named '{stem}' {scope}");
    }
    Ok(found)
}

/// Whether `path` is the public link of an installed script.
fn is_install_link(path: &Path) -> bool {
    fs::read_link(path).is_ok_and(|target| {
        target
            .components()
            .any(|part| part.as_os_str() == INSTALLED_DIR)
    })
}

pub fn describe(file: &Authored) -> String {
    format!("{} {}", kind_name(file.kind), file.path.display())
}
