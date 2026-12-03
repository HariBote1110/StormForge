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

# If this is notarytool submit, return appropriate status
if [[ "$1" == "notarytool" && "$2" == "submit" ]]; then
    # Simulate notarytool output with status line
    if [[ "${NOTARY_STATUS_OVERRIDE:-}" == "Invalid" ]]; then
        echo "   id: 00000000-0000-0000-0000-000000000000"
        echo "   status: Invalid"
        exit 0
    fi
    # Success case
    if [[ "${NOTARY_STATUS_OVERRIDE:-}" == "Accepted" ]]; then
        echo "   id: 00000000-0000-0000-0000-000000000001"
        echo "   status: Accepted"
        exit 0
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
# Try to sign with NOTARY_PROFILE but no SIGN_IDENTITY
# Should fail and not call codesign/xcrun
if sign_app "$TEST_APP_DIR" 2>/dev/null; then
    echo "FAIL: sign_app should exit non-zero"
    exit 1
fi
# Verify no codesign/xcrun was called
if grep -q 'codesign\|xcrun' "$CALL_LOG" 2>/dev/null; then
    echo "FAIL: should not have called codesign/xcrun"
    exit 1
fi
echo "PASS"

echo "=== Test 4: Notarisation with Invalid status (should fail and not staple)"
> "$CALL_LOG"
export SIGN_IDENTITY="Developer ID Application: YUKI SHIBAHARA (HMMQ7Z6976)"
export NOTARY_PROFILE="stormforge-notary"
export NOTARY_STATUS_OVERRIDE="Invalid"

# First sign the app
sign_app "$TEST_APP_DIR"
> "$CALL_LOG"

# Then try to notarise it - should fail
TEST_ZIP="$TEST_TMPDIR/TestApp-invalid.zip"
stderr_output=$( { notarise_app "$TEST_APP_DIR" "$TEST_ZIP" 2>&1 1>/dev/null; } )
exit_code=$?
if [[ $exit_code -eq 0 ]]; then
    echo "FAIL: notarise_app should exit non-zero when status is Invalid"
    exit 1
fi
if ! echo "$stderr_output" | grep -q "Invalid"; then
    echo "FAIL: stderr should mention Invalid status, got: $stderr_output"
    exit 1
fi
calls="$(cat "$CALL_LOG")"
# Should have tried to submit but NOT staple
if ! echo "$calls" | grep -q 'xcrun notarytool submit'; then
    echo "FAIL: Should have attempted submit, got: $calls"
    exit 1
fi
if echo "$calls" | grep -q 'xcrun stapler staple'; then
    echo "FAIL: Should NOT have called stapler when status is Invalid, got: $calls"
    exit 1
fi
if [[ -f "$TEST_ZIP" ]]; then
    echo "FAIL: Final zip should not have been created on failure"
    exit 1
fi
echo "PASS"

echo "=== Test 5: Notarisation with Accepted status (should succeed)"
> "$CALL_LOG"
export SIGN_IDENTITY="Developer ID Application: YUKI SHIBAHARA (HMMQ7Z6976)"
export NOTARY_PROFILE="stormforge-notary"
export NOTARY_STATUS_OVERRIDE="Accepted"

# Create a fresh app dir for this test
TEST_APP_DIR_ACCEPT="$TEST_TMPDIR/TestApp-accept.app"
mkdir -p "$TEST_APP_DIR_ACCEPT/Contents/MacOS"
touch "$TEST_APP_DIR_ACCEPT/Contents/MacOS/test-binary"

# First sign the app
sign_app "$TEST_APP_DIR_ACCEPT"
> "$CALL_LOG"

# Then notarise it - should succeed
TEST_ZIP_ACCEPT="$TEST_TMPDIR/TestApp-accept.zip"
if ! notarise_app "$TEST_APP_DIR_ACCEPT" "$TEST_ZIP_ACCEPT" 2>/dev/null; then
    echo "FAIL: notarise_app should succeed with Accepted status"
    exit 1
fi
calls="$(cat "$CALL_LOG")"
# Should have submitted
if ! echo "$calls" | grep -q 'xcrun notarytool submit'; then
    echo "FAIL: Should have called submit, got: $calls"
    exit 1
fi
# Should have stapled
if ! echo "$calls" | grep -q 'xcrun stapler staple'; then
    echo "FAIL: Should have called stapler staple, got: $calls"
    exit 1
fi
# Should have validated
if ! echo "$calls" | grep -q 'xcrun stapler validate'; then
    echo "FAIL: Should have called stapler validate, got: $calls"
    exit 1
fi
# Final zip should exist
if [[ ! -f "$TEST_ZIP_ACCEPT" ]]; then
    echo "FAIL: Final zip should have been created on success"
    exit 1
fi
echo "PASS"

echo "=== Test 6: Notarisation temp files cleanup"
# Create a fresh tmpdir to verify cleanup
CLEAN_TEST_TMPDIR="$(mktemp -d)"
NOTARY_TEST_APP="$CLEAN_TEST_TMPDIR/CleanApp.app"
mkdir -p "$NOTARY_TEST_APP/Contents/MacOS"
touch "$NOTARY_TEST_APP/Contents/MacOS/test-binary"

> "$CALL_LOG"
export SIGN_IDENTITY="Developer ID Application: YUKI SHIBAHARA (HMMQ7Z6976)"
export NOTARY_PROFILE="stormforge-notary"
export NOTARY_STATUS_OVERRIDE="Invalid"

# Source the library with TMPDIR set to our test dir
export TMPDIR="$CLEAN_TEST_TMPDIR"
sign_app "$NOTARY_TEST_APP"
notarise_app "$NOTARY_TEST_APP" "$CLEAN_TEST_TMPDIR/output.zip" 2>/dev/null || true

# Count files in TMPDIR (should only be the app dir we created)
file_count=$(find "$CLEAN_TEST_TMPDIR" -type f | grep -v "test-binary" | wc -l)
dir_count=$(find "$CLEAN_TEST_TMPDIR" -type d | grep -v "\.app" | grep -v "MacOS" | grep -v "Resources" | wc -l)

if [[ $file_count -gt 0 ]]; then
    echo "FAIL: Leftover files after notarise_app failure: $(find "$CLEAN_TEST_TMPDIR" -type f)"
    exit 1
fi

rm -rf "$CLEAN_TEST_TMPDIR"
echo "PASS"

echo ""
echo "All tests passed!"
