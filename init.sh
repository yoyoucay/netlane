#!/usr/bin/env bash
# Checks the whole project. Run it before starting work and before every commit.
# On Windows, run it from Git Bash.
set -euo pipefail
cd "$(dirname "$0")"

step() { printf '\n== %s\n' "$1"; }

command -v cargo >/dev/null || { echo "cargo not found. Install Rust from https://rustup.rs" >&2; exit 1; }

step "Commit identity"
agent='noreply@anthropic\.com|^claude-session:'
if git log -20 --format='%h %ae %ce%n%b' | grep -iE "$agent"; then
    echo "Recent commits name an AI agent. See 'Commits' in AGENTS.md." >&2
    exit 1
fi
if git config user.email | grep -iE "$agent"; then
    echo "git would commit as an AI agent. See 'Commits' in AGENTS.md." >&2
    exit 1
fi

step "Format"
cargo fmt --check

step "Lint"
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --no-default-features -- -D warnings

step "Test"
cargo test --locked

# Most of src/sys and src/tune.rs is compiled for one system only.
windows=x86_64-pc-windows-gnu
if [[ "$(uname -s)" == Linux ]]; then
    step "Lint for Windows"
    if rustup target list --installed 2>/dev/null | grep -qx "$windows" \
        && command -v x86_64-w64-mingw32-gcc >/dev/null; then
        cargo clippy --locked --all-targets --target "$windows" -- -D warnings
    else
        echo "SKIPPED: needs 'rustup target add $windows' and the package gcc-mingw-w64-x86-64"
    fi
fi

step "All checks passed"
