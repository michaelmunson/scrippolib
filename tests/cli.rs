use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

struct Fixture {
    _temp: TempDir,
    root: PathBuf,
    project: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let project = root.join("project");
        let home = root.join("home");
        fs::create_dir_all(&project).unwrap();
        fs::create_dir_all(&home).unwrap();
        Self { _temp: temp, root, project, home }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bloat-core"))
            .current_dir(&self.project)
            .env("SCRIPPO_HOME", &self.home)
            .env("BLOAT_CONFIG", self.root.join("bloat.config"))
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{args:?}: {}", text(&output));
        text(&output)
    }

    fn fails(&self, args: &[&str], message: &str) {
        let output = self.run(args);
        assert!(!output.status.success(), "unexpected success: {}", text(&output));
        assert!(text(&output).contains(message), "expected {message:?}: {}", text(&output));
    }

    fn init(&self) {
        self.ok(&["init"]);
    }

    fn lib(&self) -> PathBuf {
        self.project.join(".scrippo/lib")
    }

    /// A plain-directory registry; configure bloat to use it.
    fn registry(&self) -> Registry {
        let dir = self.root.join("registry");
        fs::create_dir_all(&dir).unwrap();
        self.ok(&["configure", &format!("registry={}", dir.display())]);
        Registry(dir)
    }
}

struct Registry(PathBuf);

impl Registry {
    fn entry(&self, name: &str, version: &str, body: &str) {
        let dir = self.0.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(format!("{name}.scrippo")),
            format!("@info\n  --name {name} --version {version} --description \"The {name} file\"\n{body}"),
        )
        .unwrap();
    }
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=t@example.com"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
}

/// Compile `file` and run it with `args`, returning what it printed.
fn compiled_output(file: &Path, args: &[&str]) -> String {
    let bash = scriptopotamus::compile_file(file).unwrap();
    let output = Command::new("bash")
        .args(["-c", &bash, "test"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A Git repository with `greet` and `hello` at `version`, tagged `v<version>`. They declare
/// the old `--package` and `--script` flags, which must keep working.
struct Repo(PathBuf);

impl Repo {
    fn new(f: &Fixture) -> Self {
        let dir = f.root.join("helpers");
        fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]);
        let repo = Self(dir);
        repo.release("1.0.0");
        repo
    }

    fn release(&self, version: &str) {
        fs::write(self.0.join("greet.scrippo"), format!("@info\n  --name greet --version {version} --package\n@import \"./support.scrippo\"\n.greet()\n  message\n")).unwrap();
        fs::write(self.0.join("hello.scrippo"), format!("@info\n  --name hello --version {version} --script\n@import \"./support.scrippo\"\n.main()\n  message\n")).unwrap();
        fs::write(self.0.join("support.scrippo"), format!("message() -> \"{version}\"\n")).unwrap();
        git(&self.0, &["add", "."]);
        git(&self.0, &["commit", "-qm", version]);
        git(&self.0, &["tag", "-a", "-m", version, &format!("v{version}")]);
    }

    fn path(&self) -> &str {
        self.0.to_str().unwrap()
    }
}

#[test]
fn init_creates_the_project_environment_and_local_installs_require_it() {
    let f = Fixture::new();
    let registry = f.registry();
    registry.entry("util", "1.0.0", "util() -> \"u\"\n");
    f.fails(&["install", "util"], "run `bloat init`");
    assert!(f.ok(&["init"]).contains("initialized"));
    assert!(f.project.join(".scrippo").is_dir());
    f.ok(&["install", "util"]);
    assert!(f.lib().join("util.scrippo").is_symlink());
}

#[test]
fn configure_prints_and_sets_the_registry() {
    let f = Fixture::new();
    assert!(f.ok(&["configure"]).contains("registry=https://github.com/michaelmunson/bloat-registry"));
    f.ok(&["configure", "registry=https://example.com/reg"]);
    assert_eq!(f.ok(&["configure"]), "registry=https://example.com/reg\neditor=\n");
    f.ok(&["configure", "editor=code --wait"]);
    assert_eq!(
        f.ok(&["configure"]),
        "registry=https://example.com/reg\neditor=code --wait\n"
    );
    f.ok(&["configure", "editor="]);
    assert!(f.ok(&["configure"]).ends_with("editor=\n"));
    f.fails(&["configure", "editor=a\nb"], "editor must be");
    f.fails(&["configure", "color=blue"], "unknown config key 'color'");
    f.fails(&["configure", "registry"], "expected key=value");
    f.fails(&["configure", "registry="], "registry must be");
}

#[test]
fn configure_carries_forward_existing_settings() {
    let f = Fixture::new();
    let old_config = f.home.join("scrippolib.config");
    let old_settings = "registry=/previous/registry\neditor=vim\n";
    fs::write(&old_config, old_settings).unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_bloat-core"))
            .current_dir(&f.project)
            .env("SCRIPPO_HOME", &f.home)
            .env_remove("BLOAT_CONFIG")
            .env_remove("SCRIPPOLIB_CONFIG")
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", text(&output));
        text(&output)
    };
    assert_eq!(run(&["configure"]), old_settings);
    run(&["configure", "editor=nvim"]);
    assert_eq!(
        fs::read_to_string(f.home.join("bloat.config")).unwrap(),
        "registry=/previous/registry\neditor=nvim\n"
    );
    assert_eq!(fs::read_to_string(old_config).unwrap(), old_settings);
}

#[test]
fn registry_names_install_update_list_info_and_uninstall() {
    let f = Fixture::new();
    f.init();
    let registry = f.registry();
    registry.entry("util", "1.0.0", "util() -> \"one\"\n");
    registry.entry("deploy", "0.2.0", ".main()\n  -> \"deploy\"\n");

    assert!(f.ok(&["info", "util"]).contains("installed:   no"));

    f.ok(&["install", "util"]);
    f.ok(&["install", "deploy"]);
    let list = f.ok(&["list"]);
    assert!(list.contains("util") && list.contains("deploy"), "{list}");
    assert!(f.lib().join("deploy.scrippo").is_symlink());
    assert!(f.project.join(".scrippo/.bloat/installs/util/content/install.json").is_file());
    assert!(!f.project.join("deploy.scrippo").exists());
    let info = f.ok(&["info", "util"]);
    assert!(info.contains("version:     1.0.0") && info.contains("source:      registry"), "{info}");
    assert!(!info.contains("kind:"), "{info}");
    f.fails(&["install", "util"], "use `bloat update util`");

    assert!(f.ok(&["update", "util"]).contains("up to date"));
    registry.entry("util", "1.1.0", "util() -> \"two\"\n");
    let out = f.ok(&["update"]);
    assert!(out.contains("updated util@1.1.0 (was 1.0.0)"), "{out}");
    assert!(out.contains("deploy is up to date"), "{out}");
    assert!(fs::read_to_string(f.lib().join("util.scrippo")).unwrap().contains("two"));
    assert!(f.ok(&["list"]).contains("1.1.0"));

    f.ok(&["uninstall", "util"]);
    f.ok(&["uninstall", "deploy"]);
    assert!(!f.lib().join("util.scrippo").exists());
    assert!(!f.lib().join("deploy.scrippo").exists());
    assert_eq!(f.ok(&["list"]), "");
    f.fails(&["uninstall", "util"], "not installed here: util");
    f.fails(&["install", "missing"], "'missing' was not found in registry");
}

#[test]
fn global_scope_follows_scrippo_home_and_is_separate_from_local() {
    let f = Fixture::new();
    let registry = f.registry();
    registry.entry("util", "1.0.0", "util() -> \"u\"\n");
    registry.entry("deploy", "1.0.0", ".main()\n  -> \"d\"\n");
    f.ok(&["install", "-g", "util"]);
    f.ok(&["install", "--global", "deploy"]);
    assert!(f.home.join("lib/util.scrippo").is_symlink());
    assert!(f.home.join("lib/deploy.scrippo").is_symlink());
    assert!(!f.home.join("scripts").exists());
    assert!(f.ok(&["list", "-g"]).contains("util"));
    assert_eq!(f.ok(&["list"]), "");
    f.fails(&["uninstall", "util"], "not installed here");
    f.ok(&["uninstall", "-g", "util"]);
    assert!(!f.home.join("lib/util.scrippo").exists());
    assert!(f.ok(&["info", "-g", "deploy"]).contains("installed:"));
}

#[test]
fn git_repositories_install_the_highest_tag_and_update_to_newer_ones() {
    let f = Fixture::new();
    f.init();
    let repo = Repo::new(&f);
    repo.release("1.9.0");
    repo.release("1.10.0");
    let out = f.ok(&["install", repo.path()]);
    assert!(out.contains("greet@1.10.0") && out.contains("hello@1.10.0"), "{out}");
    let hello = f.lib().join("hello.scrippo");
    assert_eq!(compiled_output(&hello, &["main"]), "1.10.0\n");

    assert!(f.ok(&["update"]).contains("greet, hello is up to date"));
    repo.release("2.0.0");
    // One source is one install, so updating either name updates both.
    let out = f.ok(&["update", "hello"]);
    assert!(out.contains("updated greet@2.0.0, hello@2.0.0 (was v1.10.0)"), "{out}");
    assert_eq!(compiled_output(&hello, &["main"]), "2.0.0\n");
    assert_eq!(compiled_output(&f.lib().join("greet.scrippo"), &["greet"]), "2.0.0\n");
    assert!(f.ok(&["list"]).contains("2.0.0"));
}

#[test]
fn explicit_tag_installs_that_version_only() {
    let f = Fixture::new();
    f.init();
    let repo = Repo::new(&f);
    repo.release("1.1.0");
    f.ok(&["install", "--tag", "v1.0.0", repo.path()]);
    assert_eq!(compiled_output(&f.lib().join("greet.scrippo"), &["greet"]), "1.0.0\n");
    f.fails(&["install", "--tag", "main", repo.path()], "--tag must be a stable version");
    f.fails(&["install", "--tag", "1.0.0", "util"], "--tag applies to Git repositories");
}

#[test]
fn directories_install_without_git_and_names_win_over_bare_directories() {
    let f = Fixture::new();
    f.init();
    let registry = f.registry();
    registry.entry("other", "1.0.0", "other() -> 1\n");
    let dir = f.project.join("tools");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("tools.scrippo"), "@info\n  --name tools --version 3.1.4\ntools() -> \"t\"\n").unwrap();
    // A bare `tools` is a registry name, not the directory.
    let output = f.run(&["install", "tools"]);
    assert!(!output.status.success());
    assert!(text(&output).contains("pass a path such as ./tools"), "{}", text(&output));
    f.ok(&["install", "./tools"]);
    assert!(f.lib().join("tools.scrippo").is_symlink());
    assert!(f.ok(&["list"]).contains("3.1.4"));
    // The directory path is remembered as an absolute path for updates.
    fs::write(dir.join("tools.scrippo"), "@info\n  --name tools --version 3.2.0 --package\ntools() -> \"t2\"\n").unwrap();
    assert!(f.ok(&["update", "tools"]).contains("tools@3.2.0"));
}

#[test]
fn failed_installs_and_updates_leave_the_previous_state_intact() {
    let f = Fixture::new();
    f.init();
    let repo = Repo::new(&f);
    f.ok(&["install", repo.path()]);
    // Version 2.0.0 ships a broken package: the update must fail and keep 1.0.0.
    fs::write(repo.0.join("greet.scrippo"), "@info\n  --name greet --version 2.0.0 --package\n.greet(\n").unwrap();
    git(&repo.0, &["commit", "-qam", "break"]);
    git(&repo.0, &["tag", "-a", "-m", "2", "v2.0.0"]);
    let output = f.run(&["update", "greet"]);
    assert!(!output.status.success(), "{}", text(&output));
    assert_eq!(compiled_output(&f.lib().join("greet.scrippo"), &["greet"]), "1.0.0\n");
    assert!(f.ok(&["list"]).contains("greet"));
    assert!(!fs::read_dir(&f.lib()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".scrippo-install-")));
    // Re-running update (all) reports the failure.
    let output = f.run(&["update"]);
    assert!(!output.status.success());
    assert!(text(&output).contains("update(s) failed"));
}

#[test]
fn metadata_problems_and_empty_sources_publish_nothing() {
    let f = Fixture::new();
    f.init();
    let dir = f.root.join("bad");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.scrippo"), "# no info\n").unwrap();
    f.fails(&["install", dir.to_str().unwrap()], "no installable files found");
    fs::write(dir.join("a.scrippo"), "@info\n  --name a --package\n").unwrap();
    f.fails(&["install", dir.to_str().unwrap()], "no installable files found");
    fs::write(dir.join("a.scrippo"), "@info\n  --name wrong --version 1.0.0 --package\n").unwrap();
    f.fails(&["install", dir.to_str().unwrap()], "@info name must match the filename");
    fs::write(dir.join("a.scrippo"), "@info\n  --name a --version 1.0.0 --package\n").unwrap();
    fs::write(dir.join("b.scrippo"), "@info\n  --name b --version 1.0.1 --package\n").unwrap();
    f.fails(&["install", dir.to_str().unwrap()], "share one @info version");
    assert!(!f.lib().exists() || fs::read_dir(f.lib()).unwrap().next().is_none());
    f.fails(&["install", "/nonexistent/repo"], "git failed");
}

#[test]
fn partial_uninstall_keeps_the_rest_of_a_multi_entry_source() {
    let f = Fixture::new();
    f.init();
    let dir = f.root.join("multi");
    fs::create_dir_all(&dir).unwrap();
    for name in ["one", "two"] {
        fs::write(dir.join(format!("{name}.scrippo")), format!("@info\n  --name {name} --version 1.0.0 --package\n{name}() -> \"{name}\"\n")).unwrap();
    }
    f.ok(&["install", dir.to_str().unwrap()]);
    f.ok(&["uninstall", "one"]);
    assert!(!f.lib().join("one.scrippo").exists());
    assert!(f.lib().join("two.scrippo").is_file());
    let list = f.ok(&["list"]);
    assert!(list.contains("two") && !list.contains("one"), "{list}");
    f.ok(&["uninstall", "two"]);
    assert_eq!(f.ok(&["list"]), "");
}

#[test]
fn install_hooks_run_around_publication() {
    let f = Fixture::new();
    f.init();
    let dir = f.root.join("hooked");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("hooked.scrippo"),
        "@info\n  --name hooked --version 1.0.0 --package\n@hook pre-install\n  @import ./hook-helper.bash\n  log_phase pre\n@hook post-install\n  [[ -L $PUBLIC ]] || exit 1\n  echo post >> \"$LOG\"\nhooked() -> \"h\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("hook-helper.bash"),
        "log_phase() { echo \"$1\" >> \"$LOG\"; }\n",
    )
    .unwrap();
    let log = f.root.join("hooks.log");
    let output = Command::new(env!("CARGO_BIN_EXE_bloat-core"))
        .current_dir(&f.project)
        .env("SCRIPPO_HOME", &f.home)
        .env("LOG", &log)
        .env("PUBLIC", f.lib().join("hooked.scrippo"))
        .args(["install", dir.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(fs::read_to_string(log).unwrap(), "pre\npost\n");
    let content = f.project.join(".scrippo/.bloat/installs/hooked/content");
    assert!(content.join("source/hook-helper.bash").is_file());
    let bash = fs::read_to_string(content.join("compiled/hooked.bash")).unwrap();
    assert!(!bash.contains("log_phase"));
}

#[test]
fn help_and_version() {
    let f = Fixture::new();
    let help = f.ok(&["--help"]);
    for command in ["init", "new", "edit", "delete", "install", "update", "uninstall", "list", "info", "configure"] {
        assert!(help.contains(command), "{command}: {help}");
    }
    assert!(f.ok(&["--version"]).starts_with("bloat "));
    assert!(f.ok(&["install", "--help"]).contains("--global"));
}

// ---- Imports of installed files, and repository safety ----

fn custom_repo(f: &Fixture, body: &str) -> Repo {
    let repo = Repo::new(f);
    fs::write(repo.0.join("greet.scrippo"), format!("@info\n  --name greet --version 1.0.0\n{body}")).unwrap();
    git(&repo.0, &["commit", "-qam", "custom"]);
    git(&repo.0, &["tag", "-f", "-a", "-m", "1", "v1.0.0"]);
    repo
}

#[test]
fn installing_never_runs_the_files() {
    let f = Fixture::new();
    f.init();
    let sentinel = f.root.join("executed");
    let repo = custom_repo(&f, &format!("@import \"./raw.bash\"\nx=$(touch '{0}')\ngreet() -> hello\n", sentinel.display()));
    fs::write(repo.0.join("raw.bash"), format!("touch '{}'\n", sentinel.display())).unwrap();
    git(&repo.0, &["add", "."]);
    git(&repo.0, &["commit", "-qm", "raw"]);
    git(&repo.0, &["tag", "-f", "-a", "-m", "1", "v1.0.0"]);
    f.ok(&["install", repo.path()]);
    assert!(!sentinel.exists());
}

#[test]
fn an_installed_file_imports_what_came_with_its_source() {
    let f = Fixture::new();
    f.init();
    let repo = custom_repo(&f, "@import nested\n@import scrippo/types\n.greet()\n  nested\n");
    // A support file: not installed itself, so only the snapshot can provide it.
    fs::create_dir_all(repo.0.join("packages")).unwrap();
    fs::write(repo.0.join("packages/nested.scrippo"), "nested() -> dependency\n").unwrap();
    git(&repo.0, &["add", "."]);
    git(&repo.0, &["commit", "-qm", "nested"]);
    git(&repo.0, &["tag", "-f", "-a", "-m", "1", "v1.0.0"]);
    f.ok(&["install", repo.path()]);
    assert!(!f.lib().join("nested.scrippo").exists());
    // By name, as another file would import it.
    let app = f.project.join("app.scrippo");
    fs::write(&app, "@import greet\n").unwrap();
    assert_eq!(compiled_output(&app, &["greet"]), "dependency\n");
}

#[test]
fn a_registry_bundle_keeps_its_imports_and_runs_from_the_stored_bash() {
    let f = Fixture::new();
    f.init();
    let registry = f.registry();
    registry.entry("tools", "0.2.0", "@import ./helpers/*.bash\n");
    let helpers = registry.0.join("tools/helpers");
    fs::create_dir(&helpers).unwrap();
    fs::write(helpers.join("one.bash"), "one() { echo one; }\n").unwrap();
    fs::write(helpers.join("two.bash"), "two() { echo two; }\n").unwrap();
    fs::write(helpers.join("notes.txt"), "unrelated").unwrap();
    registry.entry("unrelated", "1.0.0", "unused() -> unused\n");

    let entry_dir = registry.0.join("app's files");
    fs::create_dir(&entry_dir).unwrap();
    let source = "@info\n  --name app --version 1.0.0\n\
                  @import tools\n\
                  @import scrippo/path\n\
                  @import ./sibling.scrippo --as .sibling\n\
                  .show()\n  @import ./extra.scrippo\n  one\n  two\n  extra\n  here\n";
    fs::write(entry_dir.join("app.scrippo"), source).unwrap();
    fs::write(entry_dir.join("sibling.scrippo"), ".() -> sibling\n").unwrap();
    fs::write(entry_dir.join("extra.scrippo"), "extra() -> extra\n").unwrap();
    fs::write(registry.0.join("README.md"), "unrelated").unwrap();
    f.ok(&["install", "app"]);

    let content = f.project.join(".scrippo/.bloat/installs/app/content");
    let bundle = content.join("source");
    assert_eq!(fs::read_to_string(f.lib().join("app.scrippo")).unwrap(), source);
    for relative in [
        "app's files/extra.scrippo",
        "app's files/sibling.scrippo",
        "tools/tools.scrippo",
        "tools/helpers/one.bash",
        "tools/helpers/two.bash",
    ] {
        assert!(bundle.join(relative).is_file(), "missing {relative}");
    }
    for relative in ["README.md", "unrelated", "tools/helpers/notes.txt"] {
        assert!(!bundle.join(relative).exists(), "unexpected {relative}");
    }
    assert!(!f.lib().join("tools.scrippo").exists());

    let consumer = f.project.join("consumer.scrippo");
    fs::write(&consumer, "@import app\n").unwrap();
    assert_eq!(compiled_output(&consumer, &["sibling"]), "sibling\n");
    let output = Command::new("bash")
        .current_dir(&f.project)
        .args([content.join("compiled/app.bash").as_path(), Path::new("show")])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(
        text(&output),
        format!("one\ntwo\nextra\n{}\n", bundle.join("app's files").display())
    );

    fs::write(
        entry_dir.join("app.scrippo"),
        "@info\n  --name app --version 2.0.0\n@import ./missing.scrippo\n",
    )
    .unwrap();
    f.fails(&["update", "app"], "@import: file not found");
    assert_eq!(fs::read_to_string(f.lib().join("app.scrippo")).unwrap(), source);
    assert_eq!(compiled_output(&consumer, &["sibling"]), "sibling\n");

    fs::write(
        entry_dir.join("app.scrippo"),
        "@info\n  --name app --version 2.0.0\n.() -> updated\n",
    )
    .unwrap();
    f.ok(&["update", "app"]);
    assert_eq!(compiled_output(&f.lib().join("app.scrippo"), &[]), "updated\n");
    assert!(!bundle.join("tools").exists());
    f.ok(&["uninstall", "app"]);
    assert!(!content.exists());
}

#[cfg(unix)]
#[test]
fn repository_symlinks_and_submodules_are_rejected() {
    let f = Fixture::new();
    f.init();
    let repo = Repo::new(&f);
    std::os::unix::fs::symlink("/etc/passwd", repo.0.join("link")).unwrap();
    git(&repo.0, &["add", "."]);
    git(&repo.0, &["commit", "-qm", "link"]);
    git(&repo.0, &["tag", "v2.0.0"]);
    f.fails(&["install", repo.path()], "links and submodules");

    let f = Fixture::new();
    f.init();
    let repo = Repo::new(&f);
    let commit = String::from_utf8(Command::new("git").arg("-C").arg(&repo.0).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap();
    git(&repo.0, &["update-index", "--add", "--cacheinfo", &format!("160000,{},dep", commit.trim())]);
    git(&repo.0, &["commit", "-qm", "submodule"]);
    git(&repo.0, &["tag", "v2.0.0"]);
    f.fails(&["install", repo.path()], "links and submodules");
    // Symlinks in a plain directory are rejected too.
    let dir = f.root.join("plain");
    fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", dir.join("link")).unwrap();
    f.fails(&["install", dir.to_str().unwrap()], "links and submodules");
}

#[test]
fn simultaneous_installs_do_not_merge_or_overwrite_each_other() {
    let f = Fixture::new();
    f.init();
    let repo = Repo::new(&f);
    let start = || {
        Command::new(env!("CARGO_BIN_EXE_bloat-core"))
            .current_dir(&f.project)
            .env("SCRIPPO_HOME", &f.home)
            .args(["install", repo.path()])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap()
    };
    let (first, second) = (start(), start());
    let outputs = [first.wait_with_output().unwrap(), second.wait_with_output().unwrap()];
    assert_eq!(outputs.iter().filter(|o| o.status.success()).count(), 1);
    assert!(f.lib().join("greet.scrippo").is_file());
    assert!(!f.lib().join(".scrippo-install.lock").exists());
    assert!(!fs::read_dir(f.lib()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".scrippo-install-")));
}

#[test]
fn existing_files_and_installations_are_never_overwritten_or_removed() {
    let f = Fixture::new();
    f.init();
    let repo = Repo::new(&f);
    fs::create_dir_all(f.lib()).unwrap();
    let source = f.lib().join("greet.scrippo");
    fs::write(&source, "original").unwrap();
    f.fails(&["install", repo.path()], "destination already exists");
    assert_eq!(fs::read_to_string(&source).unwrap(), "original");
    fs::remove_file(source).unwrap();
    f.ok(&["install", repo.path()]);
    let before = fs::read(f.lib().join("greet.scrippo")).unwrap();
    f.fails(&["install", repo.path()], "destination already exists");
    assert_eq!(fs::read(f.lib().join("greet.scrippo")).unwrap(), before);
    assert!(f.ok(&["list"]).contains("greet"));
}

#[test]
fn the_scrippo_wrapper_validates_arguments_then_delegates_to_core() {
    // The wrapper is cli/bloat.scrippo compiled by scrippo-core; skip when that is not built.
    let compiler = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scriptopotamus/target/debug/scrippo-core");
    if !compiler.exists() {
        return;
    }
    let f = Fixture::new();
    let wrapper = f.root.join("bloat");
    let compiled = Command::new(&compiler)
        .arg("-c")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("cli/bloat.scrippo"))
        .output()
        .unwrap();
    assert!(compiled.status.success(), "{}", text(&compiled));
    fs::write(&wrapper, &compiled.stdout).unwrap();
    let run = |args: &[&str]| {
        Command::new("bash")
            .arg(&wrapper)
            .args(args)
            .current_dir(&f.project)
            .env("BLOAT_CORE", env!("CARGO_BIN_EXE_bloat-core"))
            .env("SCRIPPO_HOME", &f.home)
            .env("BLOAT_CONFIG", f.root.join("bloat.config"))
            .output()
            .unwrap()
    };
    assert!(text(&run(&["--version"])).starts_with("bloat "));
    let help = text(&run(&["--help"]));
    for command in ["init", "new", "edit", "delete", "install", "update", "uninstall", "list", "info", "configure"] {
        assert!(help.contains(command), "{command}: {help}");
    }
    let out = run(&["install"]);
    assert!(!out.status.success() && text(&out).contains("<name> is required"), "{}", text(&out));
    let out = run(&["install", "x", "--bogus"]);
    assert!(!out.status.success() && text(&out).contains("unknown option"), "{}", text(&out));
    let out = run(&["bogus"]);
    assert!(!out.status.success() && text(&out).contains("unknown command"), "{}", text(&out));
    assert!(run(&["init"]).status.success());
    assert!(f.project.join(".scrippo").is_dir());
    let out = run(&["new", "wrapped"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(f.lib().join("wrapped.scrippo").is_file());
    let out = run(&["new", "-g", "wrapped_global"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(f.home.join("lib/wrapped_global.scrippo").is_file());
    let out = run(&["new"]);
    assert!(!out.status.success() && text(&out).contains("<name> is required"), "{}", text(&out));
    assert!(run(&["configure", "registry=/tmp/reg"]).status.success());
    assert!(text(&run(&["configure"])).contains("registry=/tmp/reg"));
    assert!(run(&["configure", "editor=true --wait"]).status.success());
    assert!(text(&run(&["configure"])).contains("editor=true --wait\n"));
    let out = run(&["edit", "wrapped"]);
    assert!(out.status.success(), "{}", text(&out));
    // No input, so the confirmation is declined.
    let out = run(&["delete", "-g", "wrapped_global"]);
    assert!(out.status.success() && text(&out).contains("kept"), "{}", text(&out));
    assert!(f.home.join("lib/wrapped_global.scrippo").is_file());
}

#[test]
fn new_creates_one_kind_of_file_locally_and_globally() {
    let f = Fixture::new();
    f.fails(&["new", "mylib"], "run `bloat init`");
    f.init();
    f.ok(&["new", "mylib"]);
    let file = fs::read_to_string(f.lib().join("mylib.scrippo")).unwrap();
    assert!(file.starts_with("#! /usr/bin/env scrippo\n@info\n  --name mylib\n  --version 0.1.0\n"), "{file}");
    assert!(!file.contains("--script") && !file.contains("--package"), "{file}");
    assert!(file.ends_with(".()\n  -> \"root command\"\n"), "{file}");
    // It can be run, and imported by name.
    assert_eq!(compiled_output(&f.lib().join("mylib.scrippo"), &[]), "root command\n");
    let app = f.project.join("app.scrippo");
    fs::write(&app, "@import mylib\n.()\n  -> \"app\"\n").unwrap();
    assert_eq!(compiled_output(&app, &[]), "app\n");

    f.ok(&["new", "-g", "greet"]);
    assert!(f.home.join("lib/greet.scrippo").is_file());
    f.fails(&["new", "mylib"], "already exists");
    f.fails(&["new", "1bad"], "invalid name");
    f.fails(&["new", "script", "x"], "unexpected argument");
    // A global file in the older directory is not silently replaced.
    fs::create_dir_all(f.home.join("scripts")).unwrap();
    fs::write(f.home.join("scripts/old.scrippo"), "-> old\n").unwrap();
    f.fails(&["new", "-g", "old"], "already exists");
    assert!(!f.home.join("lib/old.scrippo").exists());
}

#[cfg(unix)]
#[test]
fn new_opens_the_configured_editor_and_keeps_files_when_it_fails() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    f.init();
    let editor = f.root.join("fake editor");
    let log = f.root.join("editor args");
    let config = f.root.join("scrippo.config");
    fs::write(
        &editor,
        "#!/bin/bash\nprintf '%s\\n' \"$@\" > \"$EDITOR_LOG\"\nexit \"${EDITOR_STATUS:-0}\"\n",
    )
    .unwrap();
    fs::set_permissions(&editor, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(&config, format!("editor='{}' --wait\n", editor.display())).unwrap();
    let run = |args: &[&str], status: &str| {
        Command::new(env!("CARGO_BIN_EXE_bloat-core"))
            .current_dir(&f.project)
            .env("SCRIPPO_HOME", &f.home)
            .env("SCRIPPO_CONFIG", &config)
            .env("EDITOR_LOG", &log)
            .env("EDITOR_STATUS", status)
            .args(args)
            .output()
            .unwrap()
    };
    let out = run(&["new", "edited"], "0");
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        format!("--wait\n{}\n", f.lib().join("edited.scrippo").display())
    );
    fs::remove_file(&log).unwrap();
    assert!(!run(&["new", "edited"], "0").status.success());
    assert!(!log.exists(), "an existing file must not launch the editor");
    let failed = run(&["new", "failing"], "7");
    assert!(!failed.status.success());
    assert!(text(&failed).contains("editor exited"), "{}", text(&failed));
    assert!(f.lib().join("failing.scrippo").is_file());
}

#[test]
fn new_files_are_installable_as_they_are() {
    let f = Fixture::new();
    f.init();
    let source = f.root.join("mine");
    fs::create_dir_all(&source).unwrap();
    f.ok(&["new", "mylib"]);
    f.ok(&["new", "hello"]);
    for name in ["mylib.scrippo", "hello.scrippo"] {
        fs::rename(f.lib().join(name), source.join(name)).unwrap();
    }
    let out = f.ok(&["install", "-g", &source.display().to_string()]);
    assert!(out.contains("mylib@0.1.0") && out.contains("hello@0.1.0"), "{out}");
    assert!(f.home.join("lib/mylib.scrippo").exists());
    assert!(f.home.join("lib/hello.scrippo").exists());
}

/// Run with `input` on stdin.
fn answer(f: &Fixture, args: &[&str], input: &str) -> Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = Command::new(env!("CARGO_BIN_EXE_bloat-core"))
        .current_dir(&f.project)
        .env("SCRIPPO_HOME", &f.home)
        .env("BLOAT_CONFIG", f.root.join("bloat.config"))
        .env("SCRIPPO_CONFIG", f.root.join("scrippo.config"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The command may exit without reading, closing the pipe.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child.wait_with_output().unwrap()
}

#[test]
fn delete_asks_first_in_both_scopes() {
    let f = Fixture::new();
    f.init();
    for global in [&[][..], &["-g"][..]] {
        f.ok(&[&["new", "thing"], global].concat());
        let file = if global.is_empty() { f.lib() } else { f.home.join("lib") }.join("thing.scrippo");
        let delete = [&["delete", "thing"], global].concat();
        for refusal in ["", "\n", "n\n", "nope\n"] {
            let out = answer(&f, &delete, refusal);
            assert!(out.status.success() && text(&out).contains("[y/N]"), "{}", text(&out));
            assert!(text(&out).contains("kept"), "{}", text(&out));
            assert!(file.is_file());
        }
        let out = answer(&f, &delete, "y\n");
        assert!(out.status.success() && text(&out).contains("deleted"), "{}", text(&out));
        assert!(!file.exists());
    }
    f.fails(&["delete", "thing"], "no file named 'thing.scrippo' here");
    f.fails(&["delete", "-g", "thing"], "no file named 'thing.scrippo' globally");
    f.fails(&["delete", "../thing"], "invalid name");
}

#[test]
fn delete_asks_about_each_file_sharing_a_name_and_stays_in_scope() {
    let f = Fixture::new();
    f.init();
    f.ok(&["new", "twin"]);
    fs::write(f.project.join("twin.scrippo"), "-> twin\n").unwrap();
    f.ok(&["new", "-g", "twin"]);
    let out = answer(&f, &["delete", "twin.scrippo"], "n\nyes\n");
    assert!(out.status.success(), "{}", text(&out));
    assert!(f.lib().join("twin.scrippo").is_file());
    assert!(!f.project.join("twin.scrippo").exists());
    assert!(f.home.join("lib/twin.scrippo").is_file());
    // The older global directory is part of the global scope.
    fs::create_dir_all(f.home.join("scripts")).unwrap();
    fs::write(f.home.join("scripts/twin.scrippo"), "-> older\n").unwrap();
    let out = answer(&f, &["delete", "-g", "twin"], "y\ny\n");
    assert!(out.status.success(), "{}", text(&out));
    assert!(!f.home.join("lib/twin.scrippo").exists());
    assert!(!f.home.join("scripts/twin.scrippo").exists());
}

#[test]
fn a_file_is_listed_once_when_run_from_inside_the_lib() {
    let f = Fixture::new();
    f.init();
    f.ok(&["new", "solo"]);
    let output = Command::new(env!("CARGO_BIN_EXE_bloat-core"))
        .current_dir(f.lib())
        .env("SCRIPPO_HOME", &f.home)
        .args(["delete", "solo"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    assert_eq!(text(&output).matches("[y/N]").count(), 1, "{}", text(&output));
}

#[test]
fn edit_and_delete_leave_installed_files_alone() {
    let f = Fixture::new();
    f.init();
    let registry = f.registry();
    registry.entry("util", "1.0.0", "util() -> \"u\"\n");
    registry.entry("deploy", "1.0.0", ".main()\n  -> \"d\"\n");
    f.ok(&["install", "util"]);
    f.ok(&["install", "deploy"]);
    f.ok(&["install", "-g", "deploy"]);
    for command in ["edit", "delete"] {
        for args in [&[command, "util"][..], &[command, "deploy"], &[command, "-g", "deploy"]] {
            let out = answer(&f, args, "y\n");
            assert!(!out.status.success(), "{args:?}: {}", text(&out));
            assert!(text(&out).contains("was installed by bloat"), "{args:?}: {}", text(&out));
        }
    }
    assert!(f.lib().join("util.scrippo").exists());
    assert!(f.lib().join("deploy.scrippo").exists());
    assert!(f.home.join("lib/deploy.scrippo").exists());
}

#[cfg(unix)]
#[test]
fn edit_opens_the_bloat_editor_over_scrippos_and_asks_between_matches() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    f.init();
    fs::write(f.project.join("twin.scrippo"), "-> twin\n").unwrap();
    let editor = f.root.join("editor");
    let log = f.root.join("edited");
    fs::write(&editor, format!("#!/bin/bash\nprintf '%s\\n' \"$@\" > '{}'\n", log.display())).unwrap();
    fs::set_permissions(&editor, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(f.root.join("scrippo.config"), "editor=false\n").unwrap();
    f.ok(&["configure", &format!("editor='{}' --wait", editor.display())]);

    let by_hand = f.project.join("twin.scrippo");
    let out = answer(&f, &["edit", "twin"], "");
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(fs::read_to_string(&log).unwrap(), format!("--wait\n{}\n", by_hand.display()));

    // `new` uses it too.
    let out = answer(&f, &["new", "twin"], "");
    assert!(out.status.success(), "{}", text(&out));
    let created = f.lib().join("twin.scrippo");
    assert_eq!(fs::read_to_string(&log).unwrap(), format!("--wait\n{}\n", created.display()));

    // The project lib is offered first, then the current directory.
    let out = answer(&f, &["edit", "twin"], "2\n");
    assert!(out.status.success() && text(&out).contains("edit which? [1-2]"), "{}", text(&out));
    assert_eq!(fs::read_to_string(&log).unwrap(), format!("--wait\n{}\n", by_hand.display()));
    fs::remove_file(&log).unwrap();
    for input in ["", "0\n", "3\n", "x\n"] {
        let out = answer(&f, &["edit", "twin"], input);
        assert!(!out.status.success() && text(&out).contains("nothing selected"), "{}", text(&out));
        assert!(!log.exists());
    }
    f.fails(&["edit", "absent"], "no file named 'absent.scrippo' here");
}

#[test]
fn a_detected_editor_is_not_opened_without_a_terminal() {
    let f = Fixture::new();
    f.init();
    let out = answer(&f, &["new", "quiet"], "");
    assert!(out.status.success(), "{}", text(&out));
    let out = answer(&f, &["edit", "quiet"], "");
    assert!(!out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("bloat configure editor="), "{}", text(&out));
}

#[test]
fn list_prints_a_table() {
    let f = Fixture::new();
    f.init();
    let registry = f.registry();
    registry.entry("util", "1.0.0", "util() -> \"u\"\n");
    f.ok(&["install", "util"]);
    assert_eq!(
        f.ok(&["list"]),
        "┌──────┬─────────┬──────────┐\n\
         │ NAME │ VERSION │ SOURCE   │\n\
         ├──────┼─────────┼──────────┤\n\
         │ util │ 1.0.0   │ registry │\n\
         └──────┴─────────┴──────────┘\n"
    );
}

/// What earlier versions left behind after installing a package `util` and a script
/// `deploy` from one directory, both under the id `kit`.
#[cfg(unix)]
fn old_install(f: &Fixture) -> PathBuf {
    let source = f.root.join("kit");
    fs::create_dir_all(&source).unwrap();
    for name in ["util", "deploy"] {
        fs::write(source.join(format!("{name}.scrippo")), format!("@info\n  --name {name} --version 1.0.0\n{name}_old() -> old\n")).unwrap();
    }
    let store = f.project.join(".scrippo/.scrippolib");
    for (folder, kind, name, destination) in [("packages", "package", "util", "lib"), ("scripts", "script", "deploy", "..")] {
        let content = store.join(folder).join("kit/content");
        fs::create_dir_all(content.join("source")).unwrap();
        fs::copy(source.join(format!("{name}.scrippo")), content.join(format!("source/{name}.scrippo"))).unwrap();
        fs::write(content.join("install.json"), format!(
            r#"{{"repository":"{}","tag":"1.0.0","commit":"local","kind":"{folder}","destination":"{destination}","entries":[{{"name":"{name}","version":"1.0.0","description":"","kind":"{kind}","autoload":true,"source":"{name}.scrippo"}}]}}"#,
            source.display()
        )).unwrap();
    }
    fs::create_dir_all(f.lib()).unwrap();
    let compiled = store.join("packages/kit/content/compiled");
    fs::create_dir_all(&compiled).unwrap();
    fs::write(compiled.join("util.bash"), "util_old() { echo old; }\n").unwrap();
    fs::hard_link(compiled.join("util.bash"), f.lib().join("util.bash")).unwrap();
    std::os::unix::fs::symlink(".scrippo/.scrippolib/scripts/kit/content/source/deploy.scrippo", f.project.join("deploy.scrippo")).unwrap();
    source
}

#[cfg(unix)]
#[test]
fn installs_from_earlier_versions_can_be_listed_and_uninstalled() {
    let f = Fixture::new();
    f.init();
    old_install(&f);
    let list = f.ok(&["list"]);
    assert!(list.contains("util") && list.contains("deploy"), "{list}");
    assert!(f.ok(&["info", "util"]).contains("version:     1.0.0"));
    f.fails(&["edit", "util"], "was installed by bloat");
    f.fails(&["delete", "deploy"], "was installed by bloat");
    f.ok(&["uninstall", "util"]);
    f.ok(&["uninstall", "deploy"]);
    assert!(!f.lib().join("util.bash").exists());
    assert!(!f.project.join("deploy.scrippo").exists());
    assert_eq!(f.ok(&["list"]), "");
}

#[cfg(unix)]
#[test]
fn updating_an_install_from_an_earlier_version_moves_it_to_the_new_layout() {
    let f = Fixture::new();
    f.init();
    let source = old_install(&f);
    assert_eq!(f.ok(&["update"]).matches("is up to date").count(), 2);
    for name in ["util", "deploy"] {
        fs::write(source.join(format!("{name}.scrippo")), format!("@info\n  --name {name} --version 2.0.0\n.{name}()\n  -> new\n")).unwrap();
    }
    f.ok(&["update"]);
    // The compiled file becomes a source link; each stays where it was.
    assert!(!f.lib().join("util.bash").exists());
    assert!(f.lib().join("util.scrippo").is_symlink());
    assert_eq!(compiled_output(&f.project.join("deploy.scrippo"), &["deploy"]), "new\n");
    let new_store = f.project.join(".scrippo/.bloat");
    assert!(new_store.join("installs/kit").is_dir() && new_store.join("installs/kit-2").is_dir());
    let old_store = f.project.join(".scrippo/.scrippolib");
    assert!(!old_store.join("packages/kit").exists() && !old_store.join("scripts/kit").exists());
    assert_eq!(f.ok(&["list"]).matches("2.0.0").count(), 2);
    f.ok(&["uninstall", "util"]);
    f.ok(&["uninstall", "deploy"]);
    assert_eq!(f.ok(&["list"]), "");
}

#[cfg(unix)]
#[test]
fn updating_a_snapshot_from_before_the_rename_moves_it_to_the_bloat_store() {
    let f = Fixture::new();
    f.init();
    let registry = f.registry();
    registry.entry("util", "1.0.0", "@import helper\n.()\n  helper\n");
    fs::write(registry.0.join("util/helper.scrippo"), "helper() -> previous\n").unwrap();
    f.ok(&["install", "util"]);

    let root = f.project.join(".scrippo");
    let old_store = root.join(".scrippolib");
    let new_store = root.join(".bloat");
    fs::rename(&new_store, &old_store).unwrap();
    fs::remove_dir_all(old_store.join("installs/util/content/compiled")).unwrap();
    let public = f.lib().join("util.scrippo");
    fs::remove_file(&public).unwrap();
    std::os::unix::fs::symlink(
        "../.scrippolib/installs/util/content/source/util/util.scrippo",
        &public,
    )
    .unwrap();

    assert!(f.ok(&["list"]).contains("1.0.0"));
    f.fails(&["edit", "util"], "was installed by bloat");
    assert_eq!(compiled_output(&public, &[]), "previous\n");

    registry.entry("util", "2.0.0", ".() -> current\n");
    assert!(f.ok(&["update", "util"]).contains("updated util@2.0.0"));
    assert!(!old_store.join("installs/util").exists());
    assert!(new_store.join("installs/util").is_dir());
    assert_eq!(compiled_output(&public, &[]), "current\n");
}
