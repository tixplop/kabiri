#!/usr/bin/env bash
# Installe ce qu'il faut pour développer Kabiri : nextest (dans .outils/), les paquets npm, Chromium, les crates.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=0.9.154
SHA256=4168dffaa1d41dd9490c7027e4f59fe654d0a139cebcc96bf418d42c7c4b0e31

if [ ! -x .outils/cargo-nextest ]; then
  if [ "$(uname -sm)" != "Linux x86_64" ]; then
    echo "Ce script ne sait installer nextest que sur Linux x86_64." >&2
    exit 1
  fi
  mkdir -p .outils
  tmp=$(mktemp -d .outils/telechargement.XXXXXX)
  trap 'rm -rf "$tmp"' EXIT
  curl --fail --silent --show-error --location --output "$tmp/nextest.tar.gz" \
    "https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-$VERSION/cargo-nextest-$VERSION-x86_64-unknown-linux-gnu.tar.gz"
  echo "$SHA256  $tmp/nextest.tar.gz" | sha256sum --check --quiet
  tar -xzf "$tmp/nextest.tar.gz" -C "$tmp" cargo-nextest
  mv "$tmp/cargo-nextest" .outils/cargo-nextest
fi

npm ci
npx playwright install --no-shell chromium
cargo fetch
