.PHONY: build build-release test install

# `bloat` is a scrippo script (cli/bloat.scrippo) compiled to bash, wrapping the
# `bloat-core` Rust binary that sits next to it. Compiling it needs `scrippo-core`.
SCRIPPO_CORE ?= scrippo-core

define wrapper
$(SCRIPPO_CORE) -c cli/bloat.scrippo > target/$(1)/bloat.tmp
chmod 755 target/$(1)/bloat.tmp
mv target/$(1)/bloat.tmp target/$(1)/bloat
endef

build:
	cargo build
	$(call wrapper,debug)

build-release:
	cargo build --release
	$(call wrapper,release)

test:
	cargo test

install: build-release
	install -m 755 target/release/bloat-core /usr/local/bin/bloat-core
	install -m 755 target/release/bloat /usr/local/bin/bloat

sudo-install: build-release
	sudo install -m 755 target/release/bloat-core /usr/local/bin/bloat-core
	sudo install -m 755 target/release/bloat /usr/local/bin/bloat
