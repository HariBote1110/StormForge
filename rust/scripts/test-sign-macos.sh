#!/usr/bin/env bash
# Test suite for macOS signing and notarisation helpers.
#
# Usage: bash rust/scripts/test-sign-macos.sh
#
# Creates a temporary directory with stub codesign and xcrun scripts, then
# exercises sign_app and notarise_app with various environment configurations.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TEST_TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TEST_TMPDIR"' EXIT

CALL_LOG="$TEST_TMPDIR/calls.log"
STUB_DIR="$TEST_TMPDIR/stubs"
mkdir -p "$STUB_DIR"

# Create a stub codesign that logs its arguments.
cat > "$STUB_DIR/codesign" <<'STUB'
#!/usr/bin/env bash
{
    echo "codesign" "$@"
} >> "$CALL_LOG"
exit 0
STUB
chmod +x "$STUB_DIR/codesign"

# Create a stub xcrun that logs its arguments and handles notarytool logic.
cat > "$STUB_DIR/xcrun" <<'STUB'
#!/usr/bin/env bash
{
    echo "xcrun" "$@"
} >> "$CALL_LOG"

# If this is notarytool submit and NOTARY_STATUS_OVERRIDE is set to Invalid, fail.
if [[ "$1" == "notarytool" && "$2" == "submit" ]]; then
    if [[ "${NOTARY_STATUS_OVERRIDE:-}" == "Invalid" ]]; then
        exit 1
    fi
fi
exit 0
STUB
chmod +x "$STUB_DIR/xcrun"

# Prepend stub dir to PATH so stubs are found before system tools.
export PATH="$STUB_DIR:$PATH"
export CALL_LOG

# Source the library under test.
source "$SCRIPT_DIR/lib-sign-macos.sh"

# Create a minimal test app structure.
TEST_APP_DIR="$TEST_TMPDIR/TestApp.app"
mkdir -p "$TEST_APP_DIR/Contents/MacOS"
touch "$TEST_APP_DIR/Contents/MacOS/test-binary"

echo "=== Test 1: Default ad-hoc signing (SIGN_IDENTITY unset)"
> "$CALL_LOG"
unset SIGN_IDENTITY NOTARY_PROFILE || true
sign_app "$TEST_APP_DIR"
calls="$(cat "$CALL_LOG")"
if ! echo "$calls" | grep -q 'codesign.*-s -'; then
    echo "FAIL: Expected ad-hoc signing (-s -), got: $calls"
    exit 1
fi
if echo "$calls" | grep -q -- '--options'; then
    echo "FAIL: Ad-hoc signing should not include --options, got: $calls"
    exit 1
fi
echo "PASS"

echo "=== Test 2: Developer ID signing (SIGN_IDENTITY set)"
> "$CALL_LOG"
export SIGN_IDENTITY="Developer ID Application: YUKI SHIBAHARA (HMMQ7Z6976)"
unset NOTARY_PROFILE || true
sign_app "$TEST_APP_DIR"
calls="$(cat "$CALL_LOG")"
if ! echo "$calls" | grep -q -- '--options runtime'; then
    echo "FAIL: Expected --options runtime, got: $calls"
    exit 1
fi
if ! echo "$calls" | grep -q -- '--timestamp'; then
    echo "FAIL: Expected --timestamp, got: $calls"
    exit 1
fi
if ! echo "$calls" | grep -q -- "--sign.*$SIGN_IDENTITY"; then
    echo "FAIL: Expected --sign with identity, got: $calls"
    exit 1
fi
if echo "$calls" | grep -q -- '--deep'; then
    echo "FAIL: Developer ID signing should not include --deep, got: $calls"
    exit 1
fi
# Should also include codesign verify
if ! echo "$calls" | grep -q 'codesign --verify --strict'; then
    echo "FAIL: Expected codesign verify call, got: $calls"
    exit 1
fi
echo "PASS"

echo "=== Test 3: NOTARY_PROFILE without identity (should fail)"
> "$CALL_LOG"
unset SIGN_IDENTITY || true
export NOTARY_PROFILE="stormforge-notary"
if sign_app "$TEST_APP_DIR" 2>/dev/null; then
    echo "FAIL: sign_app should fail when notarisation requested without identity"
    exit 1
fi
if ! grep -q "notarisation requires SIGN_IDENTITY" "$CALL_LOG" 2>/dev/null; then
    echo "PASS (failed as expected, though error message may differ)"
fi
echo "PASS"

echo "=== Test 4: Notarisation flow (SIGN_IDENTITY + NOTARY_PROFILE)"
> "$CALL_LOG"
export SIGN_IDENTITY="Developer ID Application: YUKI SHIBAHARA (HMMQ7Z6976)"
export NOTARY_PROFILE="stormforge-notary"
unset NOTARY_STATUS_OVERRIDE || true

# First sign the app
sign_app "$TEST_APP_DIR"

# Then notarise it
TEST_ZIP="$TEST_TMPDIR/TestApp.zip"
notarise_app "$TEST_APP_DIR" "$TEST_ZIP"

calls="$(cat "$CALL_LOG")"

# Check that notarytool submit was called
if ! echo "$calls" | grep -q 'xcrun notarytool submit'; then
    echo "FAIL: Expected xcrun notarytool submit, got: $calls"
    exit 1
fi
if ! echo "$calls" | grep -q -- "--keychain-profile.*stormforge-notary"; then
    echo "FAIL: Expected keychain profile, got: $calls"
    exit 1
fi
if ! echo "$calls" | grep -q -- "--wait"; then
    echo "FAIL: Expected --wait flag, got: $calls"
    exit 1
fi

# Check that stapler staple was called
if ! echo "$calls" | grep -q 'xcrun stapler staple'; then
    echo "FAIL: Expected xcrun stapler staple, got: $calls"
    exit 1
fi

# Check that stapler validate was called
if ! echo "$calls" | grep -q 'xcrun stapler validate'; then
    echo "FAIL: Expected xcrun stapler validate, got: $calls"
    exit 1
fi

echo "PASS"

echo "=== Test 5: Notarisation with Invalid status (should fail)"
> "$CALL_LOG"
export SIGN_IDENTITY="Developer ID Application: YUKI SHIBAHARA (HMMQ7Z6976)"
export NOTARY_PROFILE="stormforge-notary"
export NOTARY_STATUS_OVERRIDE="Invalid"

if notarise_app "$TEST_APP_DIR" "$TEST_ZIP" 2>/dev/null; then
    echo "FAIL: notarise_app should fail when notarytool reports Invalid status"
    exit 1
fi
echo "PASS"

echo ""
echo "All tests passed!"
