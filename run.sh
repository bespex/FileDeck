#!/usr/bin/env bash
# Start QuaiDeck as it is in the working tree.
#
#   ./run.sh              with hot reload: frontend changes appear at once, Rust changes rebuild and restart
#   ./run.sh --release    optimized build without packaging, then start it
#   ./run.sh --link       make this script available everywhere as `quaideck-dev`

set -euo pipefail

repo="$(dirname "$(readlink -f "${BASH_SOURCE[0]}")")"

case "${1:-}" in
  -h | --help)
    sed -n '2,7s/^# \{0,1\}//p' "$0"
    exit 0
    ;;
  --link)
    mkdir -p "$HOME/.local/bin"
    ln -sfn "$repo/run.sh" "$HOME/.local/bin/quaideck-dev"
    echo "Linked: $HOME/.local/bin/quaideck-dev -> $repo/run.sh"
    case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) echo "Note: $HOME/.local/bin is not in your PATH." ;; esac
    exit 0
    ;;
esac

cd "$repo"

for tool in npm cargo ssh; do
  command -v "$tool" >/dev/null || { echo "run.sh: $tool not found" >&2; exit 1; }
done

# Install or refresh dependencies only when package-lock.json is newer than the last install
if [[ ! -d node_modules || package-lock.json -nt node_modules/.package-lock.json ]]; then
  npm install --no-audit --no-fund
fi

if [[ "${1:-}" == --release ]]; then
  npm run --silent tauri -- build --no-bundle
  # Where cargo builds to: target/, unless configured otherwise (CARGO_TARGET_DIR, build.target-dir)
  target="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
  echo "QuaiDeck (release)"
  exec "${target:-$repo/target}/release/quaideck"
fi

# The dev server needs its fixed port; a second instance would fail with an unclear error
if (exec 3<>/dev/tcp/127.0.0.1/1430) 2>/dev/null; then
  echo "run.sh: port 1430 is in use - is another ./run.sh still running?" >&2
  exit 1
fi

echo "QuaiDeck (dev)"
exec npx tauri dev
