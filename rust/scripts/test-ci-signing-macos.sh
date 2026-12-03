#!/usr/bin/env bash
# Test suite for CI macOS signing setup and release verification.
#
# Usage: bash rust/scripts/test-ci-signing-macos.sh
#
# Covers lib-ci-signing-macos.sh, ci-signing-macos.sh and verify-macos-release.sh.
# Every tool that touches the keychain, Apple services or code signing is
# replaced by a stub placed first on PATH. Each stub appends its argv to
# $CALL_LOG. Real base64 and mktemp are used.
#
# Setting STUB_FAIL to a substring makes any stub whose logged command line
# contains that substring exit 1.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
LIB="$SCRIPT_DIR/lib-ci-signing-macos.sh"
ENTRY="$SCRIPT_DIR/ci-signing-macos.sh"
VERIFY="$SCRIPT_DIR/verify-macos-release.sh"

TEST_TMPDIR="$(mktemp -d)"
trap 'rm -rf "$TEST_TMPDIR"' EXIT

CALL_LOG="$TEST_TMPDIR/calls.log"
CAPTURE_DIR="$TEST_TMPDIR/captures"
STUB_DIR="$TEST_TMPDIR/stubs"
mkdir -p "$CAPTURE_DIR" "$STUB_DIR"
: > "$CALL_LOG"
export CALL_LOG CAPTURE_DIR

# Fixed fake keychain password produced by the openssl stub.
FAKE_KC_PASSWORD="0123456789abcdef0123456789abcdef01234567"
FAKE_P12_PASSWORD="p12-secret-TESTVALUE"

# --- Stubs -------------------------------------------------------------------

cat > "$STUB_DIR/security" <<'STUB'
#!/usr/bin/env bash
echo "security $*" >> "$CALL_LOG"
if [[ -n "${STUB_FAIL:-}" && "security $*" == *"$STUB_FAIL"* ]]; then
    exit 1
fi
if [[ "$1" == "import" && -f "$2" ]]; then
    cp "$2" "$CAPTURE_DIR/imported-p12"
fi
if [[ "$1" == "list-keychains" && " $* " != *" -s "* ]]; then
    echo '    "/Users/runner/Library/Keychains/login.keychain-db"'
    echo '    "/Library/Keychains/System.keychain"'
fi
exit 0
STUB
chmod +x "$STUB_DIR/security"

cat > "$STUB_DIR/openssl" <<STUB
#!/usr/bin/env bash
echo "openssl \$*" >> "\$CALL_LOG"
if [[ "\$1" == "rand" ]]; then
    echo "$FAKE_KC_PASSWORD"
fi
exit 0
STUB
chmod +x "$STUB_DIR/openssl"

cat > "$STUB_DIR/xcrun" <<'STUB'
#!/usr/bin/env bash
echo "xcrun $*" >> "$CALL_LOG"
if [[ -n "${STUB_FAIL:-}" && "xcrun $*" == *"$STUB_FAIL"* ]]; then
    exit 1
fi
if [[ "$1" == "notarytool" && "$2" == "store-credentials" ]]; then
    prev=""
    for arg in "$@"; do
        if [[ "$prev" == "--key" && -f "$arg" ]]; then
            cp "$arg" "$CAPTURE_DIR/imported-p8"
        fi
        prev="$arg"
    done
fi
exit 0
STUB
chmod +x "$STUB_DIR/xcrun"

for tool in codesign spctl; do
    cat > "$STUB_DIR/$tool" <<STUB
#!/usr/bin/env bash
echo "$tool \$*" >> "\$CALL_LOG"
if [[ -n "\${STUB_FAIL:-}" && "$tool \$*" == *"\$STUB_FAIL"* ]]; then
    exit 1
fi
exit 0
STUB
    chmod +x "$STUB_DIR/$tool"
done

# ditto -x -k <zip> <dest>: create a fake extracted app and record <dest>.
cat > "$STUB_DIR/ditto" <<'STUB'
#!/usr/bin/env bash
echo "ditto $*" >> "$CALL_LOG"
if [[ -n "${STUB_FAIL:-}" && "ditto $*" == *"$STUB_FAIL"* ]]; then
    exit 1
fi
if [[ "$1" == "-x" ]]; then
    mkdir -p "$4/Release.app/Contents/MacOS"
    echo "$4" > "$CAPTURE_DIR/ditto-dest"
fi
exit 0
STUB
chmod +x "$STUB_DIR/ditto"

export PATH="$STUB_DIR:$PATH"

# --- Helpers -----------------------------------------------------------------

fail() {
    echo "FAIL: $*"
    exit 1
}

set_signing_env() {
    export MACOS_CERT_P12_BASE64="$(printf 'fake-p12-bytes' | base64)"
    export MACOS_CERT_PASSWORD="$FAKE_P12_PASSWORD"
    export MACOS_SIGN_IDENTITY="Developer ID Application: Test Signer (TESTTEAM01)"
    export APPLE_API_KEY_P8_BASE64="$(printf 'fake-p8-bytes' | base64)"
    export APPLE_API_KEY_ID="KEYID-TEST-01"
    export APPLE_API_ISSUER_ID="ISSUER-TEST-01"
}

clear_signing_env() {
    unset MACOS_CERT_P12_BASE64 MACOS_CERT_PASSWORD MACOS_SIGN_IDENTITY \
          APPLE_API_KEY_P8_BASE64 APPLE_API_KEY_ID APPLE_API_ISSUER_ID \
          REQUIRE_SIGNING GITHUB_ENV || true
}

# Runs ci_signing_mode in a fresh shell.
# Sets MODE (stdout), MODE_ERR (stderr) and MODE_RC (exit status).
run_ci_signing_mode() {
    local out_file="$TEST_TMPDIR/mode.out" err_file="$TEST_TMPDIR/mode.err"
    MODE_RC=0
    ( source "$LIB"; ci_signing_mode ) >"$out_file" 2>"$err_file" || MODE_RC=$?
    MODE="$(cat "$out_file")"
    MODE_ERR="$(cat "$err_file")"
}

# Runs the entry script. Sets ENTRY_OUT (stdout+stderr) and ENTRY_RC.
run_entry() {
    ENTRY_RC=0
    ENTRY_OUT="$(bash "$ENTRY" "$@" 2>&1)" || ENTRY_RC=$?
}

# Prints the first line number in CALL_LOG containing the fixed string $1.
line_of() {
    grep -n -F -- "$1" "$CALL_LOG" | head -1 | cut -d: -f1 || true
}

# --- ci_signing_mode ---------------------------------------------------------

echo "=== Test 1: all six variables unset -> adhoc"
clear_signing_env
run_ci_signing_mode
[[ "$MODE_RC" -eq 0 ]] || fail "expected exit 0, got $MODE_RC ($MODE_ERR)"
[[ "$MODE" == "adhoc" ]] || fail "expected 'adhoc', got '$MODE'"
echo "PASS"

echo "=== Test 2: all six variables set -> signed"
clear_signing_env
set_signing_env
run_ci_signing_mode
[[ "$MODE_RC" -eq 0 ]] || fail "expected exit 0, got $MODE_RC ($MODE_ERR)"
[[ "$MODE" == "signed" ]] || fail "expected 'signed', got '$MODE'"
echo "PASS"

echo "=== Test 3: partial configuration -> error naming the missing variables"
clear_signing_env
set_signing_env
unset MACOS_CERT_PASSWORD APPLE_API_KEY_ID
run_ci_signing_mode
[[ "$MODE_RC" -ne 0 ]] || fail "partial config should exit non-zero"
[[ -z "$MODE" ]] || fail "partial config should print no mode, got '$MODE'"
[[ "$MODE_ERR" == *"MACOS_CERT_PASSWORD"* ]] || fail "stderr should name MACOS_CERT_PASSWORD, got '$MODE_ERR'"
[[ "$MODE_ERR" == *"APPLE_API_KEY_ID"* ]] || fail "stderr should name APPLE_API_KEY_ID, got '$MODE_ERR'"
echo "PASS"

echo "=== Test 4: REQUIRE_SIGNING=true with no secrets -> error"
clear_signing_env
export REQUIRE_SIGNING=true
run_ci_signing_mode
[[ "$MODE_RC" -ne 0 ]] || fail "REQUIRE_SIGNING=true with adhoc should exit non-zero"
[[ -z "$MODE" ]] || fail "should print no mode, got '$MODE'"
[[ -n "$MODE_ERR" ]] || fail "should print an error to stderr"
echo "PASS"

echo "=== Test 5: REQUIRE_SIGNING=true with all secrets -> signed"
clear_signing_env
set_signing_env
export REQUIRE_SIGNING=true
run_ci_signing_mode
[[ "$MODE_RC" -eq 0 ]] || fail "expected exit 0, got $MODE_RC ($MODE_ERR)"
[[ "$MODE" == "signed" ]] || fail "expected 'signed', got '$MODE'"
echo "PASS"

echo "=== Test 6: REQUIRE_SIGNING=false with no secrets -> adhoc"
clear_signing_env
export REQUIRE_SIGNING=false
run_ci_signing_mode
[[ "$MODE_RC" -eq 0 ]] || fail "expected exit 0, got $MODE_RC"
[[ "$MODE" == "adhoc" ]] || fail "expected 'adhoc', got '$MODE'"
echo "PASS"

# --- ci_setup_signing --------------------------------------------------------

echo "=== Test 7: ci_setup_signing runs keychain steps in order and cleans up"
clear_signing_env
set_signing_env
WORK="$TEST_TMPDIR/work-setup/stormforge-signing"   # does not exist yet
KC="$WORK/stormforge-ci.keychain-db"
GITHUB_ENV_FILE="$TEST_TMPDIR/github-env"
: > "$GITHUB_ENV_FILE"
export GITHUB_ENV="$GITHUB_ENV_FILE"
rm -f "$CAPTURE_DIR"/imported-*
: > "$CALL_LOG"

SETUP_OUT="$TEST_TMPDIR/setup.out"
SETUP_ERR="$TEST_TMPDIR/setup.err"
( source "$LIB"; ci_setup_signing "$WORK" ) >"$SETUP_OUT" 2>"$SETUP_ERR" \
    || fail "ci_setup_signing exited non-zero: $(cat "$SETUP_ERR")"

patterns=(
    "security create-keychain -p"
    "security set-keychain-settings -lut 21600 $KC"
    "security unlock-keychain -p"
    "security import $WORK/cert.p12 -k $KC"
    "security set-key-partition-list -S apple-tool:,apple: -s"
    "security list-keychains -d user -s $KC"
    "xcrun notarytool store-credentials stormforge-ci-notary --key $WORK/AuthKey.p8 --key-id KEYID-TEST-01 --issuer ISSUER-TEST-01 --keychain $KC"
)
prev=0
for p in "${patterns[@]}"; do
    n="$(line_of "$p")"
    [[ -n "$n" ]] || fail "missing call: $p (log: $(cat "$CALL_LOG"))"
    [[ "$n" -gt "$prev" ]] || fail "call out of order: $p (line $n, previous line $prev)"
    prev="$n"
done

[[ "$(cat "$CAPTURE_DIR/imported-p12")" == "fake-p12-bytes" ]] || fail "p12 was not decoded correctly"
[[ "$(cat "$CAPTURE_DIR/imported-p8")" == "fake-p8-bytes" ]] || fail "p8 was not decoded correctly"
[[ ! -e "$WORK/cert.p12" ]] || fail "cert.p12 left behind"
[[ ! -e "$WORK/AuthKey.p8" ]] || fail "AuthKey.p8 left behind"

expected_env="$(printf '%s\n' \
    "SIGN_IDENTITY=Developer ID Application: Test Signer (TESTTEAM01)" \
    "NOTARY_PROFILE=stormforge-ci-notary" \
    "NOTARY_KEYCHAIN=$KC")"
[[ "$(cat "$GITHUB_ENV_FILE")" == "$expected_env" ]] || fail "GITHUB_ENV contents wrong: $(cat "$GITHUB_ENV_FILE")"
[[ "$(cat "$SETUP_OUT")" == *"NOTARY_KEYCHAIN=$KC"* ]] || fail "stdout should echo the three lines"

# Secrets must not appear in anything we print or write to GITHUB_ENV.
for leak in "$FAKE_P12_PASSWORD" "$FAKE_KC_PASSWORD"; do
    if grep -Fq -- "$leak" "$SETUP_OUT" "$SETUP_ERR" "$GITHUB_ENV_FILE"; then
        fail "secret leaked into output or GITHUB_ENV"
    fi
done
unset GITHUB_ENV
echo "PASS"

# --- ci_cleanup_signing ------------------------------------------------------

echo "=== Test 8: ci_cleanup_signing deletes keychain and work dir"
WORK2="$TEST_TMPDIR/work-cleanup"
mkdir -p "$WORK2"
echo leftover > "$WORK2/leftover"
: > "$CALL_LOG"
( source "$LIB"; ci_cleanup_signing "$WORK2" ) || fail "cleanup should succeed"
grep -Fq -- "security delete-keychain $WORK2/stormforge-ci.keychain-db" "$CALL_LOG" \
    || fail "expected delete-keychain call, got: $(cat "$CALL_LOG")"
[[ ! -e "$WORK2" ]] || fail "work dir should be removed"
echo "PASS"

echo "=== Test 9: ci_cleanup_signing tolerates delete-keychain failure"
WORK3="$TEST_TMPDIR/work-cleanup-missing"
mkdir -p "$WORK3"
export STUB_FAIL="delete-keychain"
( source "$LIB"; ci_cleanup_signing "$WORK3" ) || fail "cleanup should ignore delete-keychain failure"
unset STUB_FAIL
[[ ! -e "$WORK3" ]] || fail "work dir should be removed even when delete fails"
echo "PASS"

# --- Entry script ------------------------------------------------------------

echo "=== Test 10: entry script setup in adhoc mode makes no security calls"
clear_signing_env
WORK4="$TEST_TMPDIR/work-adhoc"
: > "$CALL_LOG"
run_entry setup "$WORK4"
[[ "$ENTRY_RC" -eq 0 ]] || fail "adhoc setup should exit 0, got $ENTRY_RC: $ENTRY_OUT"
[[ -n "$ENTRY_OUT" ]] || fail "adhoc setup should print a notice"
if grep -Eq '^(security|xcrun|openssl) ' "$CALL_LOG"; then
    fail "adhoc setup must not touch keychain or Apple tools, got: $(cat "$CALL_LOG")"
fi
[[ ! -e "$WORK4" ]] || fail "adhoc setup should not create the work dir"
echo "PASS"

echo "=== Test 11: entry script setup in signed mode runs keychain setup"
clear_signing_env
set_signing_env
WORK5="$TEST_TMPDIR/work-entry-signed/stormforge-signing"
GITHUB_ENV_FILE2="$TEST_TMPDIR/github-env-entry"
: > "$GITHUB_ENV_FILE2"
export GITHUB_ENV="$GITHUB_ENV_FILE2"
: > "$CALL_LOG"
run_entry setup "$WORK5"
unset GITHUB_ENV
[[ "$ENTRY_RC" -eq 0 ]] || fail "signed setup should exit 0, got $ENTRY_RC: $ENTRY_OUT"
grep -Fq -- "security create-keychain" "$CALL_LOG" || fail "signed setup should create the keychain"
grep -Fq -- "NOTARY_PROFILE=stormforge-ci-notary" "$GITHUB_ENV_FILE2" || fail "GITHUB_ENV should get NOTARY_PROFILE"
echo "PASS"

echo "=== Test 12: entry script setup with partial config fails without touching keychain"
clear_signing_env
set_signing_env
unset APPLE_API_ISSUER_ID
: > "$CALL_LOG"
run_entry setup "$TEST_TMPDIR/work-partial"
[[ "$ENTRY_RC" -ne 0 ]] || fail "partial config should exit non-zero"
[[ "$ENTRY_OUT" == *"APPLE_API_ISSUER_ID"* ]] || fail "error should name APPLE_API_ISSUER_ID, got: $ENTRY_OUT"
if grep -Eq '^(security|xcrun|openssl) ' "$CALL_LOG"; then
    fail "partial config must not touch keychain, got: $(cat "$CALL_LOG")"
fi
echo "PASS"

echo "=== Test 13: entry script setup with REQUIRE_SIGNING=true and no secrets fails"
clear_signing_env
export REQUIRE_SIGNING=true
: > "$CALL_LOG"
run_entry setup "$TEST_TMPDIR/work-required"
[[ "$ENTRY_RC" -ne 0 ]] || fail "REQUIRE_SIGNING=true without secrets should exit non-zero"
if grep -Eq '^(security|xcrun|openssl) ' "$CALL_LOG"; then
    fail "must not touch keychain when refusing, got: $(cat "$CALL_LOG")"
fi
unset REQUIRE_SIGNING
echo "PASS"

echo "=== Test 14: entry script cleanup subcommand deletes keychain and dir"
WORK6="$TEST_TMPDIR/work-entry-cleanup"
mkdir -p "$WORK6"
: > "$CALL_LOG"
run_entry cleanup "$WORK6"
[[ "$ENTRY_RC" -eq 0 ]] || fail "cleanup should exit 0, got $ENTRY_RC: $ENTRY_OUT"
grep -Fq -- "security delete-keychain $WORK6/stormforge-ci.keychain-db" "$CALL_LOG" \
    || fail "expected delete-keychain call, got: $(cat "$CALL_LOG")"
[[ ! -e "$WORK6" ]] || fail "work dir should be removed"
echo "PASS"

# --- verify-macos-release.sh -------------------------------------------------

ZIP="$TEST_TMPDIR/StormForge-Native-1.0.0-macos.zip"
touch "$ZIP"

echo "=== Test 15: verify runs codesign, spctl and stapler checks in order"
: > "$CALL_LOG"
rm -f "$CAPTURE_DIR/ditto-dest"
run_entry_verify() {
    VERIFY_RC=0
    VERIFY_OUT="$(bash "$VERIFY" "$@" 2>&1)" || VERIFY_RC=$?
}
run_entry_verify "$ZIP"
[[ "$VERIFY_RC" -eq 0 ]] || fail "verify should exit 0 on success, got $VERIFY_RC: $VERIFY_OUT"
grep -Fq -- "ditto -x -k $ZIP" "$CALL_LOG" || fail "verify should extract the zip with ditto -x -k"
patterns=(
    "codesign --verify --deep --strict --verbose=2"
    "spctl --assess --type execute --verbose=4"
    "xcrun stapler validate"
)
prev=0
for p in "${patterns[@]}"; do
    n="$(line_of "$p")"
    [[ -n "$n" ]] || fail "missing call: $p (log: $(cat "$CALL_LOG"))"
    [[ "$n" -gt "$prev" ]] || fail "call out of order: $p"
    prev="$n"
done
[[ -f "$CAPTURE_DIR/ditto-dest" ]] || fail "ditto destination not recorded"
[[ ! -e "$(cat "$CAPTURE_DIR/ditto-dest")" ]] || fail "temp dir should be removed after verify"
echo "PASS"

echo "=== Test 16: verify stops at the first failing check and still cleans up"
: > "$CALL_LOG"
rm -f "$CAPTURE_DIR/ditto-dest"
export STUB_FAIL="spctl"
run_entry_verify "$ZIP"
unset STUB_FAIL
[[ "$VERIFY_RC" -ne 0 ]] || fail "verify should exit non-zero when spctl fails"
if grep -Fq -- "xcrun stapler validate" "$CALL_LOG"; then
    fail "verify should stop before stapler validate"
fi
[[ ! -e "$(cat "$CAPTURE_DIR/ditto-dest")" ]] || fail "temp dir should be removed after failure"
echo "PASS"

echo "=== Test 17: verify rejects a missing zip before extracting"
: > "$CALL_LOG"
run_entry_verify "$TEST_TMPDIR/does-not-exist.zip"
[[ "$VERIFY_RC" -ne 0 ]] || fail "missing zip should exit non-zero"
if grep -Eq '^(ditto|codesign|spctl|xcrun) ' "$CALL_LOG"; then
    fail "missing zip should not run any tool, got: $(cat "$CALL_LOG")"
fi
echo "PASS"

echo "=== Test 18: verify without arguments prints usage and fails"
run_entry_verify
[[ "$VERIFY_RC" -ne 0 ]] || fail "no arguments should exit non-zero"
echo "PASS"

echo ""
echo "All tests passed!"
