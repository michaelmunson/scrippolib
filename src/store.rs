//! What is installed where: install locations, manifests, listing and removal.
//!
//! An install of one source (a repository, directory, or registry entry) is a *group*,
//! stored at `<root>/.scrippolib/installs/<id>/content/` with an `install.json` manifest,
//! where `<root>` is the project's `.scrippo` directory (or the global one). The public
//! `<name>.scrippo` files live in the destination and link into the group.
//!
//! Older versions told packages and scripts apart, under `.scrippolib/packages` (public
//! files compiled to `<name>.bash`) and `.scrippolib/scripts`. Those are still read, and
//! move to `installs` when they are updated.
use anyhow::{Context, Result, bail};
use scriptopotamus::paths;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const INSTALLED_DIR: &str = ".scrippolib";
const INSTALLS_DIR: &str = "installs";

/// How a group is laid out on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Current,
    /// From `.scrippolib/packages`: public files are compiled `<name>.bash`.
    OldCompiled,
    /// From `.scrippolib/scripts`: a local one lives in the directory it was installed from.
    OldLinked,
}

impl Layout {
    const ALL: [Layout; 3] = [Layout::Current, Layout::OldCompiled, Layout::OldLinked];

    fn dir(self) -> &'static str {
        match self {
            Layout::Current => INSTALLS_DIR,
            Layout::OldCompiled => "packages",
            Layout::OldLinked => "scripts",
        }
    }

    /// The destination of a manifest that does not record one.
    fn default_destination(self) -> &'static str {
        match self {
            Layout::OldLinked => "scripts",
            Layout::Current | Layout::OldCompiled => "lib",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub repository: String,
    pub tag: String,
    pub commit: String,
    pub entries: Vec<ManifestEntry>,
    /// Set for registry installs: the registry the entry came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<String>,
    /// Where the public files live, relative to the store root. Empty in older manifests,
    /// which means the default for their layout.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub destination: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub repository: Option<String>,
    #[serde(default)]
    pub autoload: bool,
    #[serde(default)]
    pub source: String,
}

/// One installed source.
#[derive(Debug, Clone)]
pub struct Group {
    pub layout: Layout,
    /// The `.scrippo` directory holding `.scrippolib`.
    pub root: PathBuf,
    /// Directory holding the public files.
    pub destination: PathBuf,
    pub id: String,
    pub manifest: Manifest,
}

impl Group {
    pub fn dir(&self) -> PathBuf {
        self.root
            .join(INSTALLED_DIR)
            .join(self.layout.dir())
            .join(&self.id)
    }

    pub fn public_file(&self, name: &str) -> PathBuf {
        let extension = match self.layout {
            Layout::OldCompiled => "bash",
            Layout::Current | Layout::OldLinked => "scrippo",
        };
        self.destination.join(format!("{name}.{extension}"))
    }

    pub fn has(&self, name: &str) -> bool {
        self.manifest.entries.iter().any(|entry| entry.name == name)
    }
}

/// Where a new install called `id` is stored.
pub fn group_dir(root: &Path, id: &str) -> PathBuf {
    root.join(INSTALLED_DIR).join(INSTALLS_DIR).join(id)
}

/// Where files are kept: the store root and the lib for the public files.
pub struct Location {
    pub root: PathBuf,
    pub destination: PathBuf,
}

/// The lib that `new` and `install` write to. The local one needs an initialized project.
pub fn location(global: bool) -> Result<Location> {
    if global {
        return Ok(Location {
            root: paths::scrippo_home()?,
            destination: paths::global_lib_dir()?,
        });
    }
    let cwd = std::env::current_dir().context("failed to get current directory")?;
    let root = paths::require_project_scrippo_dir(&cwd)
        .map_err(|_| anyhow::anyhow!("run `scrippolib init` to initialize your environment"))?;
    let destination = root.join("lib");
    Ok(Location { root, destination })
}

/// Like [`location`], but `None` when there is no store root yet (nothing installed).
fn existing_root(global: bool) -> Result<Option<PathBuf>> {
    if global {
        return Ok(Some(paths::scrippo_home()?));
    }
    let cwd = std::env::current_dir().context("failed to get current directory")?;
    Ok(paths::find_project_scrippo_dir(&cwd))
}

/// `to` relative to the directory `from`. Both must be absolute and symlink-free.
pub fn relative_path(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let common = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in common..from.len() {
        out.push("..");
    }
    for part in &to[common..] {
        out.push(part);
    }
    out
}

pub fn read_manifest(group_dir: &Path) -> Result<Manifest> {
    let file = group_dir.join("content/install.json");
    let bytes = fs::read(&file).with_context(|| format!("failed to read {}", file.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("invalid manifest {}", file.display()))
}

pub fn write_manifest_at(content: &Path, manifest: &Manifest) -> Result<()> {
    let file = content.join("install.json");
    fs::write(&file, serde_json::to_vec_pretty(manifest)?)
        .with_context(|| format!("failed to write {}", file.display()))
}

pub fn write_manifest(group_dir: &Path, manifest: &Manifest) -> Result<()> {
    let file = group_dir.join("content/install.json");
    fs::write(&file, serde_json::to_vec_pretty(manifest)?)
        .with_context(|| format!("failed to write {}", file.display()))
}

/// Every installed group in the local or global scope, sorted by id within each layout.
pub fn groups(global: bool) -> Result<Vec<Group>> {
    let mut groups = Vec::new();
    let Some(root) = existing_root(global)? else {
        return Ok(groups);
    };
    let cwd = std::env::current_dir().ok().and_then(|cwd| cwd.canonicalize().ok());
    for layout in Layout::ALL {
        let store = root.join(INSTALLED_DIR).join(layout.dir());
        let Ok(items) = fs::read_dir(&store) else {
            continue;
        };
        let mut ids: Vec<_> = items
            .filter_map(|item| item.ok())
            .filter(|item| item.path().is_dir())
            .map(|item| item.file_name().to_string_lossy().into_owned())
            .collect();
        ids.sort();
        for id in ids {
            match read_manifest(&store.join(&id)) {
                Ok(manifest) => {
                    let relative = match manifest.destination.as_str() {
                        "" => layout.default_destination(),
                        other => other,
                    };
                    let destination = root.join(relative);
                    // Old local scripts are only in scope where they were installed.
                    if !global && layout == Layout::OldLinked {
                        let here = destination.canonicalize().ok();
                        if here.is_none() || here != cwd {
                            continue;
                        }
                    }
                    groups.push(Group {
                        layout,
                        root: root.clone(),
                        destination,
                        id,
                        manifest,
                    });
                }
                Err(err) => eprintln!("warning: skipping {}: {err:#}", store.join(&id).display()),
            }
        }
    }
    Ok(groups)
}

/// Groups in scope that contain an entry called `name`.
pub fn find(global: bool, name: &str) -> Result<Vec<Group>> {
    Ok(groups(global)?
        .into_iter()
        .filter(|group| group.has(name))
        .collect())
}

pub struct Listed {
    pub name: String,
    pub version: String,
    pub origin: String,
}

pub fn list(global: bool) -> Result<Vec<Listed>> {
    let mut listed: Vec<Listed> = groups(global)?
        .into_iter()
        .flat_map(|group| {
            let origin = match &group.manifest.registry {
                Some(_) => "registry".to_string(),
                None => group.manifest.repository.clone(),
            };
            group.manifest.entries.into_iter().map(move |entry| Listed {
                name: entry.name,
                version: entry.version,
                origin: origin.clone(),
            })
        })
        .collect();
    listed.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(listed)
}

/// Remove an installed entry, returning the paths that were deleted.
pub fn uninstall(global: bool, name: &str) -> Result<Vec<PathBuf>> {
    paths::validate_name(name)?;
    let found = find(global, name)?;
    if found.is_empty() {
        let scope = if global { "globally" } else { "here" };
        bail!("not installed {scope}: {name}");
    }
    let mut removed = Vec::new();
    for mut group in found {
        let public = group.public_file(name);
        if fs::symlink_metadata(&public).is_ok() {
            fs::remove_file(&public)
                .with_context(|| format!("failed to remove {}", public.display()))?;
            removed.push(public);
        }
        group.manifest.entries.retain(|entry| entry.name != name);
        let dir = group.dir();
        if group.manifest.entries.is_empty() {
            fs::remove_dir_all(&dir)
                .with_context(|| format!("failed to remove {}", dir.display()))?;
        } else {
            let _ = fs::remove_file(dir.join("content/compiled").join(format!("{name}.bash")));
            write_manifest(&dir, &group.manifest)?;
        }
    }
    Ok(removed)
}
