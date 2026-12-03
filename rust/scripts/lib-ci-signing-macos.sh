#!/usr/bin/env bash
# Helpers for macOS code signing in CI (GitHub Actions).
#
# Sourced by rust/scripts/ci-signing-macos.sh; not meant to be executed directly.
# The CI runner has no login keychain profile, so setup creates a temporary
# keychain holding the Developer ID certificate and a notarytool profile.
#
# Secrets (environment variables):
#   MACOS_CERT_P12_BASE64     - Developer ID Application certificate (.p12), base64
#   MACOS_CERT_PASSWORD       - Password for the .p12
#   MACOS_SIGN_IDENTITY       - codesign identity, e.g. "Developer ID Application: Name (TEAMID)"
#   APPLE_API_KEY_P8_BASE64   - App Store Connect API key (.p8), base64
#   APPLE_API_KEY_ID          - App Store Connect API key ID
#   APPLE_API_ISSUER_ID       - App Store Connect issuer ID
#
# Optional:
#   REQUIRE_SIGNING=true      - fail instead of falling back to ad-hoc signing
#   GITHUB_ENV                - if set, SIGN_IDENTITY, NOTARY_PROFILE and NOTARY_KEYCHAIN are appended
#
# Secret values are never printed.

CI_NOTARY_PROFILE="stormforge-ci-notary"
CI_SIGNING_SECRET_VARS="MACOS_CERT_P12_BASE64 MACOS_CERT_PASSWORD MACOS_SIGN_IDENTITY APPLE_API_KEY_P8_BASE64 APPLE_API_KEY_ID APPLE_API_ISSUER_ID"

# Prints "signed" when all six secrets are set and "adhoc" when none are.
# Returns 1 with an error on stderr for a partial configuration, or when
# REQUIRE_SIGNING=true and the result would be ad-hoc.
ci_signing_mode() {
    local var
    local missing=""
    local set_count=0
    local total=0
    for var in $CI_SIGNING_SECRET_VARS; do
        total=$((total + 1))
        if [[ -n "${!var:-}" ]]; then
            set_count=$((set_count + 1))
        else
            missing="$missing $var"
        fi
    done

    local mode
    if [[ "$set_count" -eq "$total" ]]; then
        mode="signed"
    elif [[ "$set_count" -eq 0 ]]; then
        mode="adhoc"
    else
        echo "ERROR: partial macOS signing configuration; missing:${missing}" >&2
        return 1
    fi

    if [[ "${REQUIRE_SIGNING:-}" == "true" && "$mode" == "adhoc" ]]; then
        echo "ERROR: REQUIRE_SIGNING=true but no macOS signing secrets are set" >&2
        return 1
    fi

    echo "$mode"
}

# Creates a temporary keychain in <work_dir> and stores the notarytool profile in it.
# Writes the signing variables for later workflow steps to GITHUB_ENV (if set)
# and echoes the same lines to stdout.
ci_setup_signing() {
    local work_dir="$1"
    local keychain="$work_dir/stormforge-ci.keychain-db"
    local p12_path="$work_dir/cert.p12"
    local p8_path="$work_dir/AuthKey.p8"
    local kc_password

    mkdir -p "$work_dir"
    kc_password="$(openssl rand -hex 24)"

    echo "==> Creating temporary keychain"
    security create-keychain -p "$kc_password" "$keychain"
    security set-keychain-settings -lut 21600 "$keychain"
    security unlock-keychain -p "$kc_password" "$keychain"

    echo "==> Importing Developer ID certificate"
    printf '%s' "$MACOS_CERT_P12_BASE64" | base64 --decode > "$p12_path"
    security import "$p12_path" -k "$keychain" -P "$MACOS_CERT_PASSWORD" -T /usr/bin/codesign
    security set-key-partition-list -S apple-tool:,apple: -s -k "$kc_password" "$keychain"
    security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')

    echo "==> Storing notarytool credentials"
    printf '%s' "$APPLE_API_KEY_P8_BASE64" | base64 --decode > "$p8_path"
    xcrun notarytool store-credentials "$CI_NOTARY_PROFILE" \
        --key "$p8_path" \
        --key-id "$APPLE_API_KEY_ID" \
        --issuer "$APPLE_API_ISSUER_ID" \
        --keychain "$keychain"

    rm -f "$p12_path" "$p8_path"

    local lines
    lines="SIGN_IDENTITY=$MACOS_SIGN_IDENTITY
NOTARY_PROFILE=$CI_NOTARY_PROFILE
NOTARY_KEYCHAIN=$keychain"

    if [[ -n "${GITHUB_ENV:-}" ]]; then
        printf '%s\n' "$lines" >> "$GITHUB_ENV"
    fi
    printf '%s\n' "$lines"
}

# Deletes the temporary keychain (failure ignored) and removes <work_dir>.
ci_cleanup_signing() {
    local work_dir="$1"
    local keychain="$work_dir/stormforge-ci.keychain-db"

    security delete-keychain "$keychain" >/dev/null 2>&1 || true
    rm -rf "$work_dir"
}
