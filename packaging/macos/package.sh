#!/usr/bin/env bash
# Build, sign and (optionally) notarize the macOS release artifacts:
#
#   $DIST/PDFSolo-<version>-macos-<arch>.dmg    the app on a drag-to-Applications DMG
#   $DIST/PDFSolo-cli-<version>-macos-<arch>.zip   the headless CLI
#
# Usage: packaging/macos/package.sh [--arch universal|aarch64|x86_64] [--skip-build]
#
# Signing (env):
#   MACOS_SIGN_IDENTITY   codesign identity (name or SHA-1). Default "-" = ad-hoc (local testing;
#                         Gatekeeper will reject the result on other Macs). In CI, import-cert.sh sets it.
#   MACOS_KEYCHAIN        keychain holding the identity (optional)
# Notarization (env; all three needed, and a real identity):
#   APPLE_ID, APPLE_PASSWORD (app-specific password), APPLE_TEAM_ID
set -euo pipefail
# shellcheck source=../env.sh
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
HERE="$ROOT/packaging/macos"
. "$HERE/beta-assets.sh"

ARCH=universal
if [[ -n "${PDFNOHELP_BETA:-}" ]]; then
  case "$(uname -m)" in
    arm64) ARCH=aarch64 ;;
    x86_64) ARCH=x86_64 ;;
  esac
fi
SKIP_BUILD=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch) ARCH="$2"; shift 2 ;;
    --skip-build) SKIP_BUILD=1; shift ;;
    -h | --help) sed -n '2,16p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done
case "$ARCH" in
  universal) TARGETS=(aarch64-apple-darwin x86_64-apple-darwin) ;;
  aarch64) TARGETS=(aarch64-apple-darwin) ;;
  x86_64) TARGETS=(x86_64-apple-darwin) ;;
  *) echo "unknown --arch $ARCH" >&2; exit 2 ;;
esac

# Keep in sync with LSMinimumSystemVersion in Info.plist.in.
export MACOSX_DEPLOYMENT_TARGET=11.0
IDENTITY="${MACOS_SIGN_IDENTITY:--}"
SHORT_VERSION="${VERSION%%-*}"
BUILD_NUM="$SHORT_VERSION"
DISPLAY_VERSION="$SHORT_VERSION"
APP_NAME="PDF不求人"
BUNDLE_ID="com.cybershenyi.pdfsolo"
if [[ -n "${PDFNOHELP_BETA:-}" ]]; then
  APP_NAME="PDF不求人 测试版"
  BUNDLE_ID="com.cybershenyi.pdfcraft"
  DISPLAY_VERSION="$SHORT_VERSION-beta.$PDFNOHELP_BETA"
  BUILD_NUM="232$PDFNOHELP_BETA"
fi
WORK="$CARGO_TARGET_DIR/macos-package-$DISPLAY_VERSION-$ARCH"
APP="$WORK/$APP_NAME.app"
# Until the first release to GitHub every build is a beta and says so in the artifact names;
# PDFCRAFT_CHANNEL_LABEL= (empty, not unset) names a release artifact.
CHANNEL_SUFFIX=""
if [[ -n "${PDFCRAFT_CHANNEL_LABEL-}" ]]; then CHANNEL_SUFFIX="-${PDFCRAFT_CHANNEL_LABEL-}"; fi
DMG="$DIST/$APP_NAME-$DISPLAY_VERSION-macos-$ARCH$CHANNEL_SUFFIX.dmg"
CLI_ZIP="$DIST/$APP_NAME-cli-$DISPLAY_VERSION-macos-$ARCH$CHANNEL_SUFFIX.zip"

NOTARIZE=0
if [[ "$IDENTITY" = "-" ]]; then
  warn "macOS: ad-hoc signing (no MACOS_SIGN_IDENTITY); artifacts are not notarized"
elif [[ -n "${APPLE_ID:-}" ]] && [[ -n "${APPLE_PASSWORD:-}" ]] && [[ -n "${APPLE_TEAM_ID:-}" ]]; then
  NOTARIZE=1
else
  warn "macOS: APPLE_ID / APPLE_PASSWORD / APPLE_TEAM_ID incomplete; signed but not notarized"
fi

echo "==> $APP_NAME $VERSION for macOS ($ARCH), identity: $IDENTITY, notarize: $NOTARIZE"

# ---- build -------------------------------------------------------------------------------------
profile=release
build_flags=(--release)
if [[ -n "${PDFNOHELP_BETA:-}" ]]; then
  profile=fast-beta
  build_flags=(--profile "$profile" -j "${CARGO_BUILD_JOBS:-4}" --timings)
  export CARGO_INCREMENTAL=1
fi
echo "==> Cargo profile: $profile"
if [[ "$SKIP_BUILD" = 0 ]]; then
  args=()
  for t in "${TARGETS[@]}"; do args+=(--target "$t"); done
  (cd "$ROOT" && cargo build "${build_flags[@]}" --locked -p pdfcraft -p pdfcraft-cli "${args[@]}")
fi

rm -rf "$WORK"
mkdir -p "$WORK/bin"
case "$ARCH" in
  universal) want_archs="arm64 x86_64" ;;
  aarch64)   want_archs="arm64" ;;
  x86_64)    want_archs="x86_64" ;;
esac
for bin in pdfcraft pdfcraft-cli; do
  inputs=()
  for t in "${TARGETS[@]}"; do inputs+=("$CARGO_TARGET_DIR/$t/$profile/$bin"); done
  if [[ "${#inputs[@]}" -eq 1 ]]; then
    cp "${inputs[0]}" "$WORK/bin/$bin"
  else
    lipo -create -output "$WORK/bin/$bin" "${inputs[@]}"
  fi
  # Strip only staged binaries before signing. Keep the Cargo outputs intact.
  xcrun strip -S -x "$WORK/bin/$bin"
  lipo -info "$WORK/bin/$bin"
  have_archs="$(lipo -archs "$WORK/bin/$bin" | tr ' ' '\n' | awk 'NF' | sort | paste -sd ' ' -)"
  if [[ "$have_archs" != "$want_archs" ]]; then
    echo "error: $bin architectures mismatch (want: $want_archs, has: $have_archs)" >&2
    exit 1
  fi
done

# ---- signing helpers ---------------------------------------------------------------------------
sign() {
  # Hardened runtime + secure timestamp for a real identity; ad-hoc can't be timestamped.
  local ts=(--timestamp)
  [[ "$IDENTITY" = "-" ]] && ts=(--timestamp=none)
  local kc=()
  [[ -n "${MACOS_KEYCHAIN:-}" ]] && kc=(--keychain "$MACOS_KEYCHAIN")
  codesign --force --sign "$IDENTITY" ${kc[@]+"${kc[@]}"} "${ts[@]}" "$@"
}

# `stapler staple` and `stapler validate` both fetch the ticket from Apple's CloudKit, and a dropped
# connection there (NSURLErrorDomain -1005, "Error 68") fails them although notarization worked.
# Both are idempotent, so retry with a pause; a missing or bad ticket still fails every try.
stapler_retry() {
  local try
  for try in 1 2 3 4; do
    xcrun stapler "$1" "$2" && return 0
    [[ "$try" = 4 ]] && break
    echo "stapler $1 failed (try $try of 4); retrying in $((try * 20)) s" >&2
    sleep $((try * 20))
  done
  echo "error: stapler $1 $(basename "$2") failed 4 times" >&2
  exit 1
}

notarize() {
  local file="$1" out id status
  echo "==> notarizing $(basename "$file") (this can take a few minutes)"
  out="$(xcrun notarytool submit "$file" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" \
    --team-id "$APPLE_TEAM_ID" --wait --timeout 1h --output-format json)" || true
  echo "$out"
  id="$(printf '%s' "$out" | plutil -extract id raw -o - - 2>/dev/null || true)"
  status="$(printf '%s' "$out" | plutil -extract status raw -o - - 2>/dev/null || true)"
  if [[ "$status" != "Accepted" ]]; then
    if [[ -n "$id" ]]; then
      xcrun notarytool log "$id" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" || true
    fi
    echo "error: notarization of $(basename "$file") failed (status: ${status:-unknown})" >&2
    exit 1
  fi
}

# ---- $APP_NAME.app --------------------------------------------------------------------------
echo "==> assembling $APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
# Executable and icon carry the display name (CFBundleExecutable / CFBundleIconFile).
cp "$WORK/bin/pdfcraft" "$APP/Contents/MacOS/$APP_NAME"
# The CLI too, beside the app: the ArtCraft Launcher finds `pdfcraft-cli` next to the app's
# executable and registers `pdfcraft-cli mcp` for agents.
cp "$WORK/bin/pdfcraft-cli" "$APP/Contents/MacOS/pdfcraft-cli"
if [[ -n "${PDFNOHELP_BETA:-}" ]]; then
  env -i PATH=/usr/bin:/bin HOME="$HOME" /usr/bin/xcrun swift "$HERE/BetaIcon.swift" "$ROOT/assets/app-icon/pdfsolo/app-1024.png" "$WORK/Beta.iconset"
  /usr/bin/iconutil -c icns "$WORK/Beta.iconset" -o "$APP/Contents/Resources/$APP_NAME.icns"
else
  cp "$ROOT/assets/app-icon/pdfsolo/app.icns" "$APP/Contents/Resources/$APP_NAME.icns"
fi
# Required embedded-font notices are independent of optional font inputs.
cp "$ROOT/NOTICE" "$APP/Contents/Resources/NOTICE"
# The standard About panel (PdfCraft menu > About PdfCraft) shows Credits.rtf under the version:
# the website and Discord links the in-app About dialog has (#1287).
cp "$HERE/Credits.rtf" "$APP/Contents/Resources/Credits.rtf"
copy_docs "$APP/Contents/Resources"
# OCR models: the app finds them at Contents/MacOS/../Resources/models. Before signing, so the
# bundle's seal covers them.
stage_beta_models "$APP/Contents/Resources/models"
sed -e "s/@VERSION@/$SHORT_VERSION/g" -e "s/@SHORT_VERSION@/$DISPLAY_VERSION/g" \
  -e "s/@BETA_BUILD@/$BUILD_NUM/g" -e "s/@BUILD_SHA@/${PDFCRAFT_BUILD_SHA:-unknown}/g" \
  "$HERE/Info.plist.in" >"$APP/Contents/Info.plist"
if [[ -n "${PDFNOHELP_BETA:-}" ]]; then
  plist="$APP/Contents/Info.plist"
  for i in 0 1; do plutil -replace "NSServices.$i.NSPortName" -string "$APP_NAME" "$plist"; done
  for key in CFBundleExecutable CFBundleIconFile; do plutil -replace "$key" -string "$APP_NAME" "$plist"; done
  plutil -replace CFBundleIdentifier -string "$BUNDLE_ID" "$plist"
  plutil -replace CFBundleShortVersionString -string "$SHORT_VERSION" "$plist"
  plutil -replace PdfCraftVersion -string "$DISPLAY_VERSION" "$plist"
  for key in CFBundleName CFBundleDisplayName; do plutil -replace "$key" -string "$APP_NAME" "$plist"; done
  if [[ -d "${PDFNOHELP_FONT_DIR:-}" ]]; then
    mkdir -p "$APP/Contents/Resources/DocumentFonts"
    cp "$PDFNOHELP_FONT_DIR"/*.ttf "$APP/Contents/Resources/DocumentFonts/"
  fi
fi
plutil -replace CFBundleDocumentTypes.0.CFBundleTypeIconFile -string "$APP_NAME" "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
for locale in en zh-Hans zh-Hant; do
  name="PDFNoHelp"
  if [[ "$locale" == zh-* ]]; then name="PDF不求人"; fi
  if [[ -n "${PDFNOHELP_BETA:-}" ]]; then
    if [[ "$locale" == zh-* ]]; then name="PDF不求人 测试版"; else name="PDFNoHelp Beta"; fi
  fi
  dir="$APP/Contents/Resources/$locale.lproj"
  mkdir -p "$dir"
  printf 'CFBundleName = "%s";\nCFBundleDisplayName = "%s";\n' "$name" "$name" > "$dir/InfoPlist.strings"
  plutil -lint "$dir/InfoPlist.strings"
done
printf 'APPL????' >"$APP/Contents/PkgInfo"

# Chinese + English OCR runs locally, using macOS Vision.
vision_arch=()
for arch in $want_archs; do vision_arch+=(-arch "$arch"); done
xcrun clang "${vision_arch[@]}" -O2 -fobjc-arc -framework Foundation -framework CoreGraphics \
  -framework ImageIO -framework Vision "$HERE/vision-ocr.m" -o "$APP/Contents/MacOS/pdfcraft-vision"
sign --options runtime --identifier "$BUNDLE_ID.vision" "$APP/Contents/MacOS/pdfcraft-vision"

# Compile the macOS image workspace. Local test fonts are opt-in and never committed.
swift_flags=()
for arch in $want_archs; do
  env -i PATH=/usr/bin:/bin HOME="$HOME" /usr/bin/xcrun swiftc -parse-as-library -target "$arch-apple-macosx11.0" \
    -module-cache-path "$CARGO_TARGET_DIR/solo-swift-modules" "$HERE/Images.swift" "$HERE/Compress.swift" -o "$WORK/bin/Images-$arch"
  swift_flags+=("$WORK/bin/Images-$arch")
done
lipo -create "${swift_flags[@]}" -output "$APP/Contents/MacOS/PDFSoloImages"
sign --options runtime --identifier "$BUNDLE_ID.images" "$APP/Contents/MacOS/PDFSoloImages"
cp "$CRAFT_FONTS_DIR/fonts/lxgw-wenkai-lite/OFL.txt" "$APP/Contents/Resources/LXGW-WenKai-OFL.txt"
# Sign inside-out: nested code first, then the bundle itself (no --deep on the final signature).
# The bundled CLI is nested executable code; sign it before sealing the app bundle.
sign --options runtime --identifier "$BUNDLE_ID-cli" "$APP/Contents/MacOS/pdfcraft-cli"
sign --options runtime --entitlements "$HERE/entitlements.plist" "$APP/Contents/MacOS/$APP_NAME"
sign --options runtime --entitlements "$HERE/entitlements.plist" "$APP"
codesign --verify --strict --deep --verbose=2 "$APP"
if [[ -n "${PDFNOHELP_BETA:-}" && " $want_archs " == *" $(uname -m) "* ]]; then
  [[ "$("$APP/Contents/MacOS/$APP_NAME" --version)" == "PDFNoHelp Beta $DISPLAY_VERSION" ]] || { echo "Beta version mismatch" >&2; exit 1; }
  if [[ "$IDENTITY" != "-" ]]; then
    signature=$(codesign -dv --verbose=4 "$APP" 2>&1)
    grep -q '^Authority=Developer ID Application:' <<< "$signature"
    grep -q '^Timestamp=' <<< "$signature"
    grep -q 'flags=.*(runtime)' <<< "$signature"
  fi
fi
if [[ "${PDFSOLO_APP_ONLY:-0}" == 1 && "$NOTARIZE" == 0 ]]; then exit 0; fi

if [[ "$NOTARIZE" = 1 ]]; then
  ditto -c -k --keepParent "$APP" "$WORK/$APP_NAME-notarize.zip"
  notarize "$WORK/$APP_NAME-notarize.zip"
  stapler_retry staple "$APP"
  stapler_retry validate "$APP"
  spctl --assess --type execute -vvv "$APP"
fi

# ---- DMG ---------------------------------------------------------------------------------------
echo "==> building $DMG"
STAGE="$WORK/dmg"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/$APP_NAME.app"
ln -s /Applications "$STAGE/Applications"
# Finder window layout: background, icon size and positions (packaging/macos/dmg/README.md).
mkdir -p "$STAGE/.background"
cp "$HERE/dmg/background.tiff" "$STAGE/.background/background.tiff"
cp "$HERE/dmg/dmg-layout.DS_Store" "$STAGE/.DS_Store"
rm -f "$DMG"
# `hdiutil create -srcfolder` writes the files as they are. `makehybrid -hfs` gave every file a
# com.apple.FinderInfo (a Finder location of -1,-1), which `codesign --verify --strict` rejects as
# "Finder information, or similar detritus" on the app in the image and on a copy installed from it,
# so MDM and compliance checks reported a correctly notarized app as damaged (#390). `create`
# attaches a device while it copies, which fails now and then on CI runners ("Resource busy"), so
# it gets a few tries. The volume name has no version: .DS_Store finds the background through an
# alias that includes it.
# Usage: hdiutil_retry <what> <hdiutil args…>; tries five times with growing pauses.
hdiutil_retry() {
  local what="$1" attempt
  shift
  for attempt in 1 2 3 4 5; do
    if hdiutil "$@"; then
      return 0
    fi
    [[ "$attempt" = 5 ]] && { echo "hdiutil $what failed 5 times" >&2; return 1; }
    warn "hdiutil $what failed (attempt $attempt of 5); retrying in $((attempt * 10))s"
    sleep $((attempt * 10))
  done
}
hdiutil_retry create create -srcfolder "$STAGE" -volname "$APP_NAME" -fs HFS+ -format UDZO -imagekey zlib-level=9 -ov "$DMG"
sign "$DMG"
codesign --verify --strict --verbose=2 "$DMG"
# The app inside the image must still pass --strict, so a makehybrid-style regression can't ship.
# Let macOS choose the read-only mount point. Mounting inside an external
# build directory can be refused even when the image is valid.
hdiutil_retry attach attach -nobrowse -readonly -plist "$DMG" > "$WORK/mount.plist"
MOUNT="$(/usr/bin/python3 - "$WORK/mount.plist" <<'PYTHON'
import plistlib, sys
with open(sys.argv[1], "rb") as f:
    points = [v["mount-point"] for v in plistlib.load(f)["system-entities"] if "mount-point" in v]
if len(points) != 1:
    raise SystemExit("Expected one mounted volume")
print(points[0])
PYTHON
)"
if ! codesign --verify --strict --deep --verbose=2 "$MOUNT/$APP_NAME.app"; then
  hdiutil_retry detach detach "$MOUNT" >/dev/null || true
  exit 1
fi
hdiutil_retry detach detach "$MOUNT" >/dev/null
if [[ "$NOTARIZE" = 1 ]]; then
  notarize "$DMG"
  stapler_retry staple "$DMG"
  stapler_retry validate "$DMG"
  spctl --assess --type open --context context:primary-signature -vvv "$DMG"
fi

# ---- CLI ---------------------------------------------------------------------------------------
echo "==> building $CLI_ZIP"
CLI_DIR="$WORK/$APP_NAME-cli-$VERSION-macos-$ARCH"
mkdir -p "$CLI_DIR"
cp "$WORK/bin/pdfcraft-cli" "$CLI_DIR/"
copy_docs "$CLI_DIR"
sign --options runtime "$CLI_DIR/pdfcraft-cli"
codesign --verify --strict --verbose=2 "$CLI_DIR/pdfcraft-cli"
rm -f "$CLI_ZIP"
ditto -c -k --keepParent "$CLI_DIR" "$CLI_ZIP"
# A bare Mach-O can't carry a stapled ticket; Gatekeeper looks the notarization up online.
if [[ "$NOTARIZE" = 1 ]]; then notarize "$CLI_ZIP"; fi

HOST_ARCH="$(uname -m)"
if [[ "$ARCH" = universal || ( "$ARCH" = aarch64 && "$HOST_ARCH" = arm64 ) || ( "$ARCH" = x86_64 && "$HOST_ARCH" = x86_64 ) ]]; then
  "$WORK/bin/pdfcraft-cli" --version
elif [[ "$ARCH" = x86_64 ]] && arch -x86_64 /usr/bin/true 2>/dev/null; then
  arch -x86_64 "$WORK/bin/pdfcraft-cli" --version
else
  warn "macOS: skipped pdfcraft-cli --version (cannot execute $ARCH binary on $HOST_ARCH host without Rosetta)"
fi
echo "==> done"
ls -lh "$DMG" "$CLI_ZIP"
