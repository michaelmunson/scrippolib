#!/usr/bin/env bash

main() (
  set -euo pipefail

  for tool in git make cargo; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      printf 'Installing Bloat requires %s.\n' "$tool" >&2
      exit 1
    fi
  done

  bin_dir=${INSTALL_DIR:-"$HOME/.local/bin"}
  for name in bloat bloat-core; do
    if [[ -d "$bin_dir/$name" ]]; then
      printf 'Cannot replace directory %s/%s\n' "$bin_dir" "$name" >&2
      exit 1
    fi
  done

  work_dir=$(mktemp -d "${TMPDIR:-/tmp}/bloat-install.XXXXXXXX")
  trap 'rm -rf -- "$work_dir"' EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM

  # Cargo resolves Bloat's Scriptopotamus dependency from the sibling checkout.
  git clone --depth 1 --branch main https://github.com/michaelmunson/scriptopotamus.git "$work_dir/scriptopotamus"
  git clone --depth 1 --branch main https://github.com/michaelmunson/bloat.git "$work_dir/bloat"
  CARGO_TARGET_DIR=target make -C "$work_dir/scriptopotamus" build-release
  PATH="$work_dir/scriptopotamus/target/release:$PATH" CARGO_TARGET_DIR=target \
    make -C "$work_dir/bloat" build-release SCRIPPO_CORE=scrippo-core

  mkdir -p -- "$bin_dir"
  bin_dir=$(CDPATH= cd -- "$bin_dir" && pwd)
  release_dir="$work_dir/bloat/target/release"
  install -m 755 -- "$release_dir/bloat" "$release_dir/bloat-core" "$bin_dir/"

  printf 'Installed bloat and bloat-core in %s\n' "$bin_dir"
  if [[ :$PATH: != *":$bin_dir:"* ]]; then
    printf 'Add this directory to PATH with: export PATH=%q:"$PATH"\n' "$bin_dir"
  fi
)

main
