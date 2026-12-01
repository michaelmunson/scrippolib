//! Choosing the user's editor and opening a file in it.
use crate::config::Config;
use anyhow::{Context, Result, bail};
use std::io::IsTerminal;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Editor {
    /// Set by the user, with `scrippolib configure editor=...` or scrippo's `editor`.
    Configured(String),
    /// Found on this system because nothing is configured.
    Detected(String),
}

/// The configured editor, else the first of `nvim`, `$VISUAL`, `$EDITOR`, `vim`, `vi` and
/// `nano` that is available.
pub fn resolve() -> Result<Option<Editor>> {
    let mut configured = Config::load()?.editor;
    if configured.is_empty() {
        configured = scriptopotamus::config::Config::load()?.editor;
    }
    if !configured.is_empty() {
        return Ok(Some(Editor::Configured(configured)));
    }
    let env = |key: &str| std::env::var(key).ok();
    Ok(detect(env, on_path).map(Editor::Detected))
}

fn detect(
    env: impl Fn(&str) -> Option<String>,
    available: impl Fn(&str) -> bool,
) -> Option<String> {
    let installed = |name: &str| available(name).then(|| name.to_string());
    let from_env = |key: &str| env(key).filter(|value| !value.trim().is_empty());
    installed("nvim")
        .or_else(|| from_env("VISUAL"))
        .or_else(|| from_env("EDITOR"))
        .or_else(|| ["vim", "vi", "nano"].into_iter().find_map(installed))
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| is_executable(&dir.join(program)))
    })
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.is_file()
}

/// Open `path` in the editor and wait for it. Returns `false` without opening anything when
/// there is no editor to use: none was found, or one was only detected and this is not an
/// interactive terminal (where an editor such as nvim would hang).
pub fn open(path: &Path) -> Result<bool> {
    let command = match resolve()? {
        Some(Editor::Configured(command)) => command,
        Some(Editor::Detected(command))
            if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() =>
        {
            command
        }
        _ => return Ok(false),
    };
    // Run through bash so the command may carry arguments and quoting (`code --wait`).
    let status = Command::new("bash")
        .arg("-c")
        .arg(format!("{command} \"$@\""))
        .arg("scrippolib-editor")
        .arg(path)
        .status()
        .context("failed to launch editor")?;
    if !status.success() {
        bail!("editor exited with {status}");
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::detect;

    fn pick(env: &[(&str, &str)], installed: &[&str]) -> Option<String> {
        detect(
            |key| {
                env.iter()
                    .find(|(name, _)| *name == key)
                    .map(|(_, value)| value.to_string())
            },
            |program| installed.contains(&program),
        )
    }

    #[test]
    fn detection_prefers_nvim_then_the_environment_then_common_editors() {
        let env = [("VISUAL", "code --wait"), ("EDITOR", "emacs")];
        assert_eq!(pick(&env, &["vim", "nvim"]).as_deref(), Some("nvim"));
        assert_eq!(pick(&env, &["vim"]).as_deref(), Some("code --wait"));
        assert_eq!(pick(&env[1..], &["vim"]).as_deref(), Some("emacs"));
        assert_eq!(pick(&[("EDITOR", " ")], &["nano", "vim"]).as_deref(), Some("vim"));
        assert_eq!(pick(&[], &["nano"]).as_deref(), Some("nano"));
        assert_eq!(pick(&[], &[]), None);
    }
}
