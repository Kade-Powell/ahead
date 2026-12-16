## Install the AHEAD preview with Cargo

Use current stable Rust and install the [platform prerequisites](building-from-source.md).
AHEAD builds from a public Git tag. Specifying the package name selects the
editor and its Git credential helper from the workspace.

```sh
cargo install --locked --git https://github.com/Kade-Powell/ahead.git --tag ahead-v0.0.1 ahead
```

Cargo installs both executables in its bin directory, usually
`$HOME/.cargo/bin`. Run `ahead` in the directory you want to edit.
For a local checkout build, run `cargo install --locked --path .` instead.

### Code Mode host

Models that require Code Mode need the matching `ahead-code-mode-host`
executable beside `ahead`. On macOS and Linux, use Bash to prepare the
checksum-verified sandboxed V8 dependencies from the same tag and install the
host into the same Cargo bin directory.

```bash
git clone --depth 1 --branch ahead-v0.0.1 https://github.com/Kade-Powell/ahead.git ahead-preview
cd ahead-preview
source scripts/ensure-code-mode-v8.sh && cargo install --locked --path ahead-code-mode-host
```

The sandboxed V8 assets cover Apple silicon and Intel Macs, plus x86-64 and
ARM64 Linux with glibc. Code Mode is unavailable on Windows. See the
[build guide](building-from-source.md) for the development loop and macOS bundle.
