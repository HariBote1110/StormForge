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
STDERR_FILE="$TEST_TMPDIR/test4-stderr.txt"
if notarise_app "$TEST_APP_DIR" "$TEST_ZIP" 2>"$STDERR_FILE"; then
    echo "FAIL: notarise_app should exit non-zero when status is Invalid"
    exit 1
fi
stderr_output="$(cat "$STDERR_FILE")"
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

export SIGN_IDENTITY="Developer ID Application: YUKI SHIBAHARA (HMMQ7Z6976)"
export NOTARY_PROFILE="stormforge-notary"
export NOTARY_STATUS_OVERRIDE="Invalid"

# Note: mktemp is called with TMPDIR set, so notarise_app will use the right dir
sign_app "$NOTARY_TEST_APP"
notarise_app "$NOTARY_TEST_APP" "$CLEAN_TEST_TMPDIR/output.zip" 2>/dev/null || true

# After notarise_app failure, temp dirs should be cleaned up
# Only the app dir should remain in CLEAN_TEST_TMPDIR
leftover_dirs=$(find "$CLEAN_TEST_TMPDIR" -maxdepth 1 -type d ! -name "CleanApp.app" ! -path "$CLEAN_TEST_TMPDIR")
if [[ -n "$leftover_dirs" ]]; then
    echo "FAIL: Leftover temp directories: $leftover_dirs"
    exit 1
fi

rm -rf "$CLEAN_TEST_TMPDIR"
unset TMPDIR
echo "PASS"

echo "=== Test 7: NOTARY_KEYCHAIN set -> notarytool submit passes --keychain <path>"
> "$CALL_LOG"
export SIGN_IDENTITY="Developer ID Application: YUKI SHIBAHARA (HMMQ7Z6976)"
export NOTARY_PROFILE="stormforge-ci-notary"
export NOTARY_STATUS_OVERRIDE="Accepted"
export NOTARY_KEYCHAIN="$TEST_TMPDIR/stormforge-ci.keychain-db"

TEST_APP_DIR_KC="$TEST_TMPDIR/TestApp-keychain.app"
mkdir -p "$TEST_APP_DIR_KC/Contents/MacOS"
touch "$TEST_APP_DIR_KC/Contents/MacOS/test-binary"

if ! notarise_app "$TEST_APP_DIR_KC" "$TEST_TMPDIR/TestApp-keychain.zip" 2>/dev/null; then
    echo "FAIL: notarise_app should succeed with Accepted status"
    exit 1
fi
calls="$(cat "$CALL_LOG")"
if ! echo "$calls" | grep -Fq -- "--keychain $NOTARY_KEYCHAIN"; then
    echo "FAIL: submit should pass --keychain <path>, got: $calls"
    exit 1
fi
echo "PASS"

echo "=== Test 8: NOTARY_KEYCHAIN set and Invalid -> log hint includes --keychain <path>"
> "$CALL_LOG"
export NOTARY_STATUS_OVERRIDE="Invalid"
TEST_APP_DIR_KC_HINT="$TEST_TMPDIR/TestApp-keychain-hint.app"
mkdir -p "$TEST_APP_DIR_KC_HINT/Contents/MacOS"
touch "$TEST_APP_DIR_KC_HINT/Contents/MacOS/test-binary"
STDERR_FILE_KC="$TEST_TMPDIR/test8-stderr.txt"
if notarise_app "$TEST_APP_DIR_KC_HINT" "$TEST_TMPDIR/TestApp-keychain-hint.zip" 2>"$STDERR_FILE_KC"; then
    echo "FAIL: notarise_app should exit non-zero when status is Invalid"
    exit 1
fi
if ! grep -Fq -- "xcrun notarytool log 00000000-0000-0000-0000-000000000000 --keychain-profile stormforge-ci-notary --keychain $NOTARY_KEYCHAIN" "$STDERR_FILE_KC"; then
    echo "FAIL: log hint should include --keychain <path>, got: $(cat "$STDERR_FILE_KC")"
    exit 1
fi
echo "PASS"

echo "=== Test 9: NOTARY_KEYCHAIN unset -> submit has no --keychain argument"
> "$CALL_LOG"
unset NOTARY_KEYCHAIN
export NOTARY_STATUS_OVERRIDE="Accepted"
TEST_APP_DIR_NOKC="$TEST_TMPDIR/TestApp-nokc.app"
mkdir -p "$TEST_APP_DIR_NOKC/Contents/MacOS"
touch "$TEST_APP_DIR_NOKC/Contents/MacOS/test-binary"
if ! notarise_app "$TEST_APP_DIR_NOKC" "$TEST_TMPDIR/TestApp-nokc.zip" 2>/dev/null; then
    echo "FAIL: notarise_app should succeed with Accepted status"
    exit 1
fi
calls="$(cat "$CALL_LOG")"
if echo "$calls" | grep -Eq -- ' --keychain( |$)'; then
    echo "FAIL: submit should not pass --keychain when NOTARY_KEYCHAIN is unset, got: $calls"
    exit 1
fi
echo "PASS"

echo ""
echo "All tests passed!"
