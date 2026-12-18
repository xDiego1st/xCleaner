#!/usr/bin/env bash
set -euo pipefail

if [ -x "$HOME/.cargo/bin/rustc" ]; then
  echo "[xCleaner] Rust already installed: $("$HOME/.cargo/bin/rustc" --version)"
  exit 0
fi

echo "[xCleaner] Installing minimal Rust toolchain (~550 MB, skipping rust-docs)..."
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
  | sh -s -- -y --profile minimal --default-toolchain stable --no-modify-path

export PATH="$HOME/.cargo/bin:$PATH"
rustup component add clippy rustfmt
echo "[xCleaner] Installed: $(rustc --version) / $(cargo --version)"
