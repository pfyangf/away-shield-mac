#!/usr/bin/env bash
# Check that a release tag (vX.Y.Z) matches the app version in
# src-tauri/tauri.conf.json, src-tauri/Cargo.toml and package.json.
# Usage: scripts/check-release-version.sh <tag> [repo-root]
set -euo pipefail

tag="${1:-}"
root="${2:-$(cd "$(dirname "$0")/.." && pwd)}"

if [[ ! "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "::error::Release tag '$tag' must look like vX.Y.Z (for example v0.1.1)." >&2
  exit 1
fi
want="${tag#v}"

read_json_version() {
  node -e 'const v = JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).version; if (typeof v !== "string") process.exit(2); process.stdout.write(v)' "$1"
}

conf_version="$(read_json_version "$root/src-tauri/tauri.conf.json")"
pkg_version="$(read_json_version "$root/package.json")"
cargo_version="$(awk '
  /^\[package\]/ { in_pkg = 1; next }
  /^\[/ { in_pkg = 0 }
  in_pkg && /^version[[:space:]]*=/ { gsub(/[" ]/, ""); sub(/^version=/, ""); print; exit }
' "$root/src-tauri/Cargo.toml")"

status=0
check() {
  if [[ "$2" != "$want" ]]; then
    echo "::error::$1 version '$2' does not match tag $tag (expected $want)." >&2
    status=1
  else
    echo "$1 version $2 matches $tag"
  fi
}
check "src-tauri/tauri.conf.json" "$conf_version"
check "src-tauri/Cargo.toml" "$cargo_version"
check "package.json" "$pkg_version"

if [[ $status -eq 0 ]]; then
  echo "version=$want"
fi
exit $status
