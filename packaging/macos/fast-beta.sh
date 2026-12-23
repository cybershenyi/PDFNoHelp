#!/usr/bin/env bash
# Usage: bash packaging/macos/fast-beta.sh 13
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ $# == 1 && "$1" =~ ^[1-9][0-9]*$ ]] || { echo "Expected beta number" >&2; exit 2; }
export PDFNOHELP_BETA="$1" PDFSOLO_APP_ONLY=1
unset APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID
if [[ -z "${MACOS_SIGN_IDENTITY:-}" ]]; then
  MACOS_SIGN_IDENTITY=$(security find-identity -v -p codesigning | awk '/"Developer ID Application:/{n++; id=$2} END{if(n==1)print id}')
fi
export MACOS_SIGN_IDENTITY
[[ -n "$MACOS_SIGN_IDENTITY" && "$MACOS_SIGN_IDENTITY" != "-" ]] || { echo "Set MACOS_SIGN_IDENTITY to a Developer ID Application identity" >&2; exit 1; }
if [[ -d ../.cargo/bin && -d ../.rustup ]]; then
  export CARGO_HOME="${CARGO_HOME:-$(cd .. && pwd)/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$(cd .. && pwd)/.rustup}"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
export TMPDIR="${CARGO_TARGET_DIR:-$PWD/target}/fast-beta-tmp"
mkdir -p "$TMPDIR"
if [[ -d target/local-beta-fonts ]]; then
  export PDFNOHELP_FONT_DIR="${PDFNOHELP_FONT_DIR:-$PWD/target/local-beta-fonts}"
fi
exec bash packaging/macos/package.sh
