#!/usr/bin/env bash
# Helpers for macOS code signing and notarisation.
#
# Usage:
#   source rust/scripts/lib-sign-macos.sh
#   sign_app /path/to/App.app
#   notarise_app /path/to/App.app /path/to/output.zip
#
# Environment variables:
#   SIGN_IDENTITY   - Identity for codesign (default: "-" for ad-hoc)
#   NOTARY_PROFILE  - Keychain profile for notarytool (empty = skip notarisation)
#   NOTARY_KEYCHAIN - Optional keychain path holding NOTARY_PROFILE (empty = notarytool's default search list)

# code sign an app bundle.
#
# If SIGN_IDENTITY is "-" or unset, uses ad-hoc signing (current behaviour).
# If SIGN_IDENTITY is set to a Developer ID identity, signs with hardened runtime,
# timestamp, and verification.
# If NOTARY_PROFILE is set, requires SIGN_IDENTITY to be set and non-ad-hoc.
sign_app() {
    local app_dir="$1"
    local sign_identity="${SIGN_IDENTITY:--}"

    # If notarisation is requested, enforce that an identity is set.
    if [[ -n "${NOTARY_PROFILE:-}" && "$sign_identity" == "-" ]]; then
        echo "ERROR: notarisation requires SIGN_IDENTITY to be set (not ad-hoc)" >&2
        return 1
    fi

    if [[ "$sign_identity" == "-" ]]; then
        # Ad-hoc signing (current behaviour).
        codesign --force --deep -s - "$app_dir"
    else
        # Developer ID signing with hardened runtime.
        codesign --force --options runtime --timestamp --sign "$sign_identity" "$app_dir"

        # Verify the signature.
        codesign --verify --strict --verbose=2 "$app_dir"
    fi
}

# Notarise an app bundle and staple the result.
#
# Requires SIGN_IDENTITY to be set and not ad-hoc.
# Creates a temporary directory with a zip, submits for notarisation,
# waits for Accepted status, staples the app, then re-zips and cleans up.
notarise_app() {
    local app_dir="$1"
    local final_zip="$2"
    local sign_identity="${SIGN_IDENTITY:--}"
    local notary_profile="${NOTARY_PROFILE:-}"

    if [[ -z "$notary_profile" ]]; then
        echo "ERROR: NOTARY_PROFILE not set" >&2
        return 1
    fi

    if [[ "$sign_identity" == "-" || -z "$sign_identity" ]]; then
        echo "ERROR: notarisation requires SIGN_IDENTITY to be set (not ad-hoc)" >&2
        return 1
    fi

    # Create a temporary directory for submission.
    local temp_dir
    temp_dir="$(mktemp -d)"
    local temp_zip="$temp_dir/notarise.zip"

    echo "==> Zipping for notarisation"
    local parent_dir="$(dirname "$app_dir")"
    local app_name="$(basename "$app_dir")"
    (cd "$parent_dir" && ditto -c -k --keepParent "$app_name" "$temp_zip")

    echo "==> Submitting for notarisation"
    local notary_keychain="${NOTARY_KEYCHAIN:-}"
    local submit_output
    if [[ -n "$notary_keychain" ]]; then
        submit_output=$(xcrun notarytool submit "$temp_zip" --keychain-profile "$notary_profile" --keychain "$notary_keychain" --wait 2>&1)
    else
        submit_output=$(xcrun notarytool submit "$temp_zip" --keychain-profile "$notary_profile" --wait 2>&1)
    fi
    local submit_exit=$?

    # Check both exit code and output status
    if [[ $submit_exit -ne 0 ]]; then
        echo "ERROR: notarytool submit failed" >&2
        echo "$submit_output" >&2
        rm -rf "$temp_dir"
        return 1
    fi

    # Verify the status is Accepted (not Invalid or other state)
    if ! echo "$submit_output" | grep -q "status: Accepted"; then
        echo "ERROR: notarisation was not accepted. Status output:" >&2
        echo "$submit_output" >&2
        # Try to extract submission ID for user to check logs
        local submission_id
        submission_id=$(echo "$submit_output" | grep "id:" | awk '{print $NF}' | head -1)
        if [[ -n "$submission_id" ]]; then
            echo "To check submission details, run:" >&2
            local log_keychain_opt=""
            if [[ -n "$notary_keychain" ]]; then
                log_keychain_opt=" --keychain $notary_keychain"
            fi
            echo "xcrun notarytool log $submission_id --keychain-profile $notary_profile$log_keychain_opt" >&2
        fi
        rm -rf "$temp_dir"
        return 1
    fi

    echo "==> Stapling the app"
    xcrun stapler staple "$app_dir"

    echo "==> Validating staple"
    xcrun stapler validate "$app_dir"

    echo "==> Creating final zip with stapled app"
    rm -f "$final_zip"
    (cd "$parent_dir" && ditto -c -k --keepParent "$app_name" "$final_zip")

    # Clean up temporary directory
    rm -rf "$temp_dir"

    echo "==> Notarisation complete: $final_zip"
}
