#!/bin/sh
# Installs the latest Reelhand release for Linux or macOS.
#   curl -fsSL https://raw.githubusercontent.com/digitaldanis/reelhand/main/install.sh | sh
# REELHAND_BIN chooses another folder than ~/.local/bin.
set -eu

main() {
  case "$(uname -s)" in
    Linux) os=unknown-linux-gnu ;;
    Darwin) os=apple-darwin ;;
    *) fail "this system is not supported; on Windows use install.ps1" ;;
  esac
  case "$(uname -m)" in
    x86_64 | amd64) cpu=x86_64 ;;
    arm64 | aarch64) cpu=aarch64 ;;
    *) fail "there is no build for $(uname -m)" ;;
  esac
  name="reelhand-$cpu-$os"
  bin="${REELHAND_BIN:-$HOME/.local/bin}"
  url="https://github.com/digitaldanis/reelhand/releases/latest/download"
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT

  echo "Downloading $name ..."
  curl -fsSL "$url/$name.tar.gz" -o "$tmp/$name.tar.gz"
  curl -fsSL "$url/$name.tar.gz.sha256" -o "$tmp/$name.tar.gz.sha256"
  (
    cd "$tmp"
    if command -v sha256sum >/dev/null; then
      sha256sum -c "$name.tar.gz.sha256" >/dev/null
    else
      shasum -a 256 -c "$name.tar.gz.sha256" >/dev/null
    fi
  ) || fail "the download is damaged"
  tar xzf "$tmp/$name.tar.gz" -C "$tmp"
  mkdir -p "$bin"
  # A new file instead of writing into one that may be running.
  cp "$tmp/$name/reelhand" "$bin/.reelhand.new"
  chmod 755 "$bin/.reelhand.new"
  mv "$bin/.reelhand.new" "$bin/reelhand"

  echo "Installed $("$bin/reelhand" --version) in $bin"
  case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "Add this folder to your PATH: $bin" ;;
  esac
  for tool in ffmpeg yt-dlp; do
    command -v "$tool" >/dev/null || echo "Still needed: $tool"
  done
  echo "Next: reelhand init"
}

fail() {
  echo "Error: $1" >&2
  exit 1
}

main
