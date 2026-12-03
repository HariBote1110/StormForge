#!/usr/bin/env bash
# Entry point for macOS signing in CI. See lib-ci-signing-macos.sh for the secrets used.
#
# Usage:
#   bash rust/scripts/ci-signing-macos.sh setup <work_dir>
#   bash rust/scripts/ci-signing-macos.sh cleanup <work_dir>
#
# setup:   with no signing secrets, prints a notice and exits 0 without touching
#          the keychain (ad-hoc build). With all secrets, sets up the keychain.
# cleanup: removes the temporary keychain and <work_dir>.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

# Source the CI signing library.
source "$SCRIPT_DIR/lib-ci-signing-macos.sh"

usage() {
    echo "usage: $0 {setup|cleanup} <work_dir>" >&2
    exit 2
}

if [[ $# -ne 2 ]]; then
    usage
fi

command_name="$1"
work_dir="$2"

case "$command_name" in
    setup)
        mode="$(ci_signing_mode)"
        if [[ "$mode" == "adhoc" ]]; then
            echo "==> No macOS signing secrets set: building ad-hoc signed app"
            exit 0
        fi
        ci_setup_signing "$work_dir"
        ;;
    cleanup)
        ci_cleanup_signing "$work_dir"
        ;;
    *)
        usage
        ;;
esac
