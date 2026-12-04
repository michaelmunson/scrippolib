# bloat


The package manager for [scrippo](../scriptopotamus) files. It replaces the
`scrippo -i` / `-ls` / `-rm` commands, and it now owns `scrippo -n` as `bloat new`.

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/michaelmunson/bloat/main/install.sh | bash
```

The installer uses Git, Make, and a Rust toolchain with a native linker. It builds
the Scriptopotamus compiler it needs and installs `bloat` and `bloat-core` into
`~/.local/bin`. Pass `INSTALL_DIR` to Bash to choose a different directory and add
that directory to `PATH` if needed.

## Usage

```bash
bloat init                         # create .scrippo in this directory
bloat new <name> [-g]              # create a starter file in lib, open your editor
bloat edit <name> [-g]             # open a file you wrote
bloat delete <name> [-g]           # delete one, after asking
bloat install <name> [-g]          # registry name, Git URL/repository, or directory
bloat update [<name>] [-g]         # one install, or everything in the scope
bloat uninstall <name> [-g]
bloat list [-g]
bloat info <name> [-g]             # installed metadata, else the registry's entry
bloat configure [<key>=<value>]    # print / set settings: registry, editor
bloat --help
bloat --version
```

`-g` / `--global` targets `~/.scrippo` (or `SCRIPPO_HOME`); without it, `new` and `install`
write to the nearest initialized project's `.scrippo/lib` (run `bloat init` first).

## One kind of file

There are no separate "packages" and "scripts". Any `.scrippo` file in a lib can be run
(`scrippo <name>`) and imported (`@import <name>`), and is autoloaded as a shell command
unless its `@info` says `--autoload disable`. The older `~/.scrippo/scripts` directory is
still searched. `--package` and `--script` in `@info` are accepted and ignored.

## `<name>`

* A bare name (`shell`) is installed from the configured registry.
* Anything else is a source: a Git URL, a Git checkout, or a plain directory. Use `./name` for
  a directory whose name is also a valid registry name.
* `install --tag <version>` pins a stable Git tag (`1.2.3` or `v1.2.3`).

Every `.scrippo` file whose `@info` declares `--name` and `--version` is installed: the source
tree is kept, and `<name>.scrippo` in the lib links into it. `@hook pre-install` /
`post-install` run, and a failed install or update leaves the previous state intact. Imports
are resolved when a file is run or imported, not at install time. An installed file looks
first at what came with it (its own directory, then the source's root, `packages/` and
`.scrippo/lib/`).

Packages and scripts installed by earlier versions keep working with `list`, `info`,
`update` and `uninstall`. Updating one turns it into a linked source file where it already
is, so a compiled `<name>.bash` becomes `<name>.scrippo`.

## Your own files

`edit` and `delete` work on the `<name>.scrippo` files you write, such as those `new` creates:
without `-g`, in the project's `.scrippo/lib` and the current directory; with it, in the global
`lib` and `scripts`. When two files share the name, `edit` asks which one and `delete` asks
about each. Installed files are refused; use `update` and `uninstall` for those.

### Editor

`new` and `edit` use the first of:

1. `bloat configure editor=<command>` (for example `editor=nvim` or `editor='code --wait'`;
   `editor=` unsets it)
2. scrippo's own `editor` setting (`scrippo --configure editor=...`)
3. `nvim`, then `$VISUAL`, `$EDITOR`, `vim`, `vi` and `nano`

The file path is appended to the command. An editor found by step 3 is only opened from an
interactive terminal; otherwise `new` just creates the file.

## Registry

The default registry is <https://github.com/michaelmunson/bloat-registry>; change it with
`bloat configure registry=<url>` (a Git URL or a directory). It is a repository of
`.scrippo` files with `@info`, in any layout. Registries
are not tagged: an entry's version is its `@info --version` on the default branch, and `update`
installs it when that version is higher than the installed one.

Settings are stored in `$SCRIPPO_HOME/bloat.config` (override the path with
`BLOAT_CONFIG`).

## Build

`bloat` is a scrippo script, like `scrippo` itself: [cli/bloat.scrippo](cli/bloat.scrippo)
declares the commands, options and usage text, and `make build` compiles it to
`target/debug/bloat`, a bash script that validates its arguments and then execs
`bloat-core`, the Rust binary doing the work (found next to it; override with
`BLOAT_CORE`). Both must sit side by side, as `make install` arranges.

```bash
make build      # cargo build + compile the wrapper (needs ../scriptopotamus built: make build there)
make test
make install    # /usr/local/bin/bloat and bloat-core
```

`bloat-core` depends on the `scriptopotamus` crate (the scrippo compiler) by path, so
`../scriptopotamus` must be checked out next to this repository.
