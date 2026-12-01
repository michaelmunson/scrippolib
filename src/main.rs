use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use scriptopotamus::paths;
use scrippolib::authored;
use scrippolib::config::{self, Config};
use scrippolib::install::{self, Outcome, Request};
use scrippolib::source::{self, Target};
use scrippolib::{editor, registry, store, table};
use std::io::Write;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "scrippolib", version, about = "Package manager for scrippo files")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Initialize a new scrippolib project (creates .scrippo here)
    Init,
    /// Create a file in .scrippo/lib and open it in your editor
    New {
        name: String,
        /// Create in ~/.scrippo/lib (or SCRIPPO_HOME) instead of the current project
        #[arg(short, long)]
        global: bool,
    },
    /// Open a file you wrote in your editor
    Edit {
        name: String,
        /// Look in ~/.scrippo (or SCRIPPO_HOME) instead of the current project
        #[arg(short, long)]
        global: bool,
    },
    /// Delete a file you wrote, after asking for confirmation
    Delete {
        name: String,
        /// Look in ~/.scrippo (or SCRIPPO_HOME) instead of the current project
        #[arg(short, long)]
        global: bool,
    },
    /// Install from the registry, a Git repository, or a directory
    Install {
        /// A registry name, a Git URL/repository, or a directory (use ./name for a directory
        /// whose name is also a valid registry name)
        name: String,
        /// Install into ~/.scrippo (or SCRIPPO_HOME) instead of the current project
        #[arg(short, long)]
        global: bool,
        /// Exact stable version tag to install from a Git repository (default: highest)
        #[arg(long, value_name = "VERSION")]
        tag: Option<String>,
    },
    /// Update one install, or everything installed when no name is given
    Update {
        name: Option<String>,
        #[arg(short, long)]
        global: bool,
    },
    /// Remove an installed file
    Uninstall {
        name: String,
        #[arg(short, long)]
        global: bool,
    },
    /// List installed files
    List {
        #[arg(short, long)]
        global: bool,
    },
    /// Show information about an installed or registry file
    Info {
        name: String,
        #[arg(short, long)]
        global: bool,
    },
    /// Print settings, or set them (registry=<url>, editor=<command>)
    Configure {
        #[arg(value_name = "KEY=VALUE")]
        options: Vec<String>,
    },
}

fn main() {
    if let Err(err) = run(Cli::parse()) {
        eprintln!("scrippolib: {err:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Init => {
            let path = paths::initialize_environment(&std::env::current_dir()?)?;
            println!("initialized {}", path.display());
            Ok(())
        }
        Command::New { name, global } => {
            let path = scrippolib::create::create(global, &name)?;
            println!("created {}", path.display());
            editor::open(&path)
                .with_context(|| format!("created {}, but could not edit it", path.display()))?;
            Ok(())
        }
        Command::Edit { name, global } => run_edit(&name, global),
        Command::Delete { name, global } => run_delete(&name, global),
        Command::Install { name, global, tag } => run_install(&name, global, tag),
        Command::Update { name, global } => run_update(name.as_deref(), global),
        Command::Uninstall { name, global } => {
            for path in store::uninstall(global, &name)? {
                println!("removed {}", path.display());
            }
            Ok(())
        }
        Command::List { global } => run_list(global),
        Command::Info { name, global } => run_info(&name, global),
        Command::Configure { options } => config::apply_configure(&options),
    }
}

fn run_install(name: &str, global: bool, tag: Option<String>) -> Result<()> {
    let target = source::classify(name);
    let request = Request {
        target: target.clone(),
        tag,
        global,
        registry: Config::load()?.registry,
    };
    let result = install::install(&request);
    if let (Err(err), Target::Registry(_)) = (&result, &target) {
        if std::path::Path::new(name).is_dir() {
            bail!("{err:#}\nhint: to install the directory ./{name}, pass a path such as ./{name}");
        }
    }
    print_installed(&result?, "installed");
    Ok(())
}

fn print_installed(installed: &install::Installed, verb: &str) {
    let names = installed
        .entries
        .iter()
        .map(|(name, version)| format!("{name}@{version}"))
        .collect::<Vec<_>>()
        .join(", ");
    let from = installed
        .replaced
        .as_ref()
        .map(|old| format!(" (was {old})"))
        .unwrap_or_default();
    println!(
        "{verb} {names}{from} [{} {}]",
        installed.tag, installed.commit
    );
    for file in &installed.files {
        println!("  {}", file.display());
    }
}

fn run_update(name: Option<&str>, global: bool) -> Result<()> {
    let updates = install::update(name, global)?;
    if updates.is_empty() {
        println!("nothing installed");
        return Ok(());
    }
    let mut failed = 0;
    for update in updates {
        match update.result {
            Ok(Outcome::Installed(installed)) => print_installed(&installed, "updated"),
            Ok(Outcome::UpToDate { names, version }) => {
                println!("{} is up to date ({version})", names.join(", "))
            }
            Err(err) => {
                failed += 1;
                eprintln!("scrippolib: {}: {err:#}", update.label);
            }
        }
    }
    if failed > 0 {
        bail!("{failed} update(s) failed");
    }
    Ok(())
}

fn run_list(global: bool) -> Result<()> {
    let rows: Vec<_> = store::list(global)?
        .into_iter()
        .map(|item| [item.name, item.version, item.origin])
        .collect();
    if !rows.is_empty() {
        print!("{}", table::render(["NAME", "VERSION", "SOURCE"], &rows));
    }
    Ok(())
}

fn run_info(name: &str, global: bool) -> Result<()> {
    let installed = store::find(global, name)?;
    if !installed.is_empty() {
        for group in installed {
            let Some(entry) = group.manifest.entries.iter().find(|e| e.name == name) else {
                continue;
            };
            println!("name:        {}", entry.name);
            println!("version:     {}", entry.version);
            println!("description: {}", entry.description);
            field("author", entry.author.as_deref());
            field("license", entry.license.as_deref());
            field("repository", entry.repository.as_deref());
            match &group.manifest.registry {
                Some(registry) => println!("source:      registry {registry}"),
                None => println!("source:      {}", group.manifest.repository),
            }
            println!("tag:         {} ({})", group.manifest.tag, group.manifest.commit);
            println!("installed:   {}", group.public_file(name).display());
        }
        return Ok(());
    }
    let config = Config::load()?;
    let fetched = registry::fetch(&config.registry)?;
    let found = fetched.find(name);
    if found.is_empty() {
        bail!("'{name}' is not installed and was not found in registry {}", config.registry);
    }
    for entry in found {
        let metadata = &entry.info.metadata;
        println!("name:        {}", entry.info.name);
        println!("version:     {}", source::version_string(&entry.info.version));
        println!("description: {}", entry.info.description);
        field("author", metadata.author.as_deref());
        field("license", metadata.license.as_deref());
        field("repository", metadata.repository.as_deref());
        println!("source:      registry {}", config.registry);
        println!("installed:   no (scrippolib install {name})");
    }
    Ok(())
}

fn run_edit(name: &str, global: bool) -> Result<()> {
    let mut files = authored::find(global, name)?;
    let file = if files.len() == 1 {
        files.remove(0)
    } else {
        choose(files)?
    };
    if !editor::open(&file)? {
        bail!(
            "no editor to open {} (set one with `scrippolib configure editor=<command>`)",
            file.display()
        );
    }
    Ok(())
}

/// Ask which of several files sharing a name is meant.
fn choose(mut files: Vec<PathBuf>) -> Result<PathBuf> {
    for (index, file) in files.iter().enumerate() {
        println!("{}) {}", index + 1, file.display());
    }
    let answer = ask(&format!("edit which? [1-{}] ", files.len()))?;
    match answer.parse::<usize>() {
        Ok(number) if (1..=files.len()).contains(&number) => Ok(files.remove(number - 1)),
        _ => bail!("nothing selected"),
    }
}

fn run_delete(name: &str, global: bool) -> Result<()> {
    for file in authored::find(global, name)? {
        let answer = ask(&format!("delete {}? [y/N] ", file.display()))?;
        if matches!(answer.to_ascii_lowercase().as_str(), "y" | "yes") {
            std::fs::remove_file(&file)
                .with_context(|| format!("failed to delete {}", file.display()))?;
            println!("deleted {}", file.display());
        } else {
            println!("kept {}", file.display());
        }
    }
    Ok(())
}

/// Print `prompt` and read one trimmed line; end of input reads as an empty answer.
fn ask(prompt: &str) -> Result<String> {
    print!("{prompt}");
    std::io::stdout().flush()?;
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line)? == 0 {
        println!();
    }
    Ok(line.trim().to_string())
}

fn field(label: &str, value: Option<&str>) {
    if let Some(value) = value {
        println!("{:<12} {value}", format!("{label}:"));
    }
}
