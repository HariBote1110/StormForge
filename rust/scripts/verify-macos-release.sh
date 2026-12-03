#!/usr/bin/env bash
# Verify a released macOS zip: code signature, Gatekeeper assessment and notarisation staple.
#
# Usage: bash rust/scripts/verify-macos-release.sh <zip>
#
# Extracts the zip into a temporary directory, then runs codesign, spctl and
# stapler validate on the single .app inside. Exits non-zero on the first failure.
set -euo pipefail

if [[ $# -ne 1 ]]; then
    echo "usage: $0 <zip>" >&2
    exit 2
fi

zip_path="$1"
if [[ ! -f "$zip_path" ]]; then
    echo "ERROR: zip not found: $zip_path" >&2
    exit 1
fi

work_dir="$(mktemp -d)"
trap 'rm -rf "$work_dir"' EXIT

echo "==> Extracting $zip_path"
ditto -x -k "$zip_path" "$work_dir"

app_count="$(find "$work_dir" -maxdepth 1 -name '*.app' -type d | wc -l | tr -d ' ')"
if [[ "$app_count" -ne 1 ]]; then
    echo "ERROR: expected exactly one .app in $zip_path, found $app_count" >&2
    exit 1
fi
app_path="$(find "$work_dir" -maxdepth 1 -name '*.app' -type d)"

echo "==> Checking code signature"
codesign --verify --deep --strict --verbose=2 "$app_path"

echo "==> Checking Gatekeeper assessment"
spctl --assess --type execute --verbose=4 "$app_path"

echo "==> Validating notarisation staple"
xcrun stapler validate "$app_path"

echo "==> Verified: $zip_path"
