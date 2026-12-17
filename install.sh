#!/bin/sh
set -eu

REPO="${ROSETTA_REPO:-tiagoyuzoyoshida/rosetta}"
INSTALL_DIR="${ROSETTA_INSTALL_DIR:-$HOME/.local/bin}"

fail() {
  printf 'rosetta install: %s\n' "$1" >&2
  exit 1
}

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=macos ;;
  *) fail "unsupported OS: $(uname -s)" ;;
esac

case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  aarch64 | arm64) arch=aarch64 ;;
  *) fail "unsupported architecture: $(uname -m)" ;;
esac

command -v curl >/dev/null 2>&1 || fail "curl is required"

url="https://github.com/${REPO}/releases/latest/download/rosetta-${os}-${arch}"
mkdir -p "$INSTALL_DIR"
tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
curl -fsSL "$url" -o "$tmp" || fail "download failed: $url"
chmod 755 "$tmp"
mv "$tmp" "$INSTALL_DIR/rosetta"
printf 'rosetta installed to %s/rosetta\n' "$INSTALL_DIR"
printf 'In a repository: rosetta init\n'

case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) printf 'add %s to your PATH\n' "$INSTALL_DIR" ;;
esac
