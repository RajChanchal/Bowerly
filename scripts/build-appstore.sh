#!/usr/bin/env bash
# Builds Bowerly for the Mac App Store: a sandboxed universal (Apple Silicon +
# Intel) app, signed and packaged as a .pkg, and optionally uploads it.
#
# The GitHub DMG is built as before (tauri build); this script only adds
# src-tauri/tauri.appstore.conf.json (App Sandbox) on top.
#
# Needs, in the login keychain:
#   "Apple Distribution: <name> (<TEAM_ID>)"             signs the app
#   "3rd Party Mac Developer Installer: <name> (<TEAM_ID>)"  (shown as
#   "Mac Installer Distribution" in the portal) signs the .pkg
# and a Mac App Store provisioning profile for the bundle ID.
#
# Environment:
#   TEAM_ID               Apple team ID (10 characters)
#   PROFILE               path to the .provisionprofile
#   BUILD_NUMBER          CFBundleVersion, must grow with every upload (default: date)
#   APP_IDENTITY          optional, default "Apple Distribution: … (TEAM_ID)" found in the keychain
#   INSTALLER_IDENTITY    optional, default "3rd Party Mac Developer Installer: … (TEAM_ID)"
#   UPLOAD=1              upload to App Store Connect afterwards, with
#   ASC_KEY_ID, ASC_ISSUER_ID   an App Store Connect API key whose
#                         AuthKey_<ASC_KEY_ID>.p8 is in ~/.appstoreconnect/private_keys/
#
# Usage: TEAM_ID=ABCDE12345 PROFILE=~/Downloads/Bowerly_MAS.provisionprofile scripts/build-appstore.sh
set -euo pipefail

cd "$(dirname "$0")/.."
: "${TEAM_ID:?set TEAM_ID}"
: "${PROFILE:?set PROFILE to the Mac App Store provisioning profile}"
BUNDLE_ID=$(node -p "require('./src-tauri/tauri.conf.json').identifier")
VERSION=$(node -p "require('./src-tauri/tauri.conf.json').version")
BUILD_NUMBER=${BUILD_NUMBER:-$(date -u +%Y%m%d%H%M)}

find_identity() { security find-identity -v -p "$2" | grep -F "$1" | grep -F "($TEAM_ID)" | grep -v REVOKED | head -1 | sed -E 's/.*"(.*)".*/\1/'; }
APP_IDENTITY=${APP_IDENTITY:-$(find_identity "Apple Distribution:" codesigning)}
INSTALLER_IDENTITY=${INSTALLER_IDENTITY:-$(security find-identity -v | grep -E "(3rd Party Mac Developer Installer|Mac Installer Distribution).*\($TEAM_ID\)" | head -1 | sed -E 's/.*"(.*)".*/\1/')}
[ -n "$APP_IDENTITY" ] || { echo "No valid 'Apple Distribution' certificate for team $TEAM_ID in the keychain." >&2; exit 1; }
[ -n "$INSTALLER_IDENTITY" ] || { echo "No 'Mac Installer Distribution' certificate for team $TEAM_ID in the keychain." >&2; exit 1; }
echo "App:       $APP_IDENTITY"
echo "Installer: $INSTALLER_IDENTITY"
echo "Version:   $VERSION ($BUILD_NUMBER)"

# The profile must be for this app and this team.
PROFILE_PLIST=$(mktemp)
security cms -D -i "$PROFILE" > "$PROFILE_PLIST"
PROFILE_APP_ID=$(/usr/libexec/PlistBuddy -c "Print :Entitlements:com.apple.application-identifier" "$PROFILE_PLIST")
[ "$PROFILE_APP_ID" = "$TEAM_ID.$BUNDLE_ID" ] || { echo "The profile is for $PROFILE_APP_ID, not $TEAM_ID.$BUNDLE_ID." >&2; exit 1; }

rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null

# Universal build with the App Store config; Tauri doesn't sign it (signed below).
EXTRA_CONF=$(mktemp -t appstore).json
node -e "
const c=require('./src-tauri/tauri.appstore.conf.json');
delete c['\$comment']; // Tauri's schema allows no extra keys.
c.bundle.macOS.bundleVersion='$BUILD_NUMBER';
c.bundle.macOS.entitlements='$(pwd)/src-tauri/entitlements.appstore.plist';
c.bundle.macOS.infoPlist='$(pwd)/src-tauri/Info.appstore.plist';
require('fs').writeFileSync('$EXTRA_CONF', JSON.stringify(c));"
env -u APPLE_SIGNING_IDENTITY -u APPLE_CERTIFICATE \
  npx tauri build --target universal-apple-darwin --bundles app --config "$EXTRA_CONF"

APP=src-tauri/target/universal-apple-darwin/release/bundle/macos/Bowerly.app
OUT=src-tauri/target/universal-apple-darwin/release/bundle/appstore
mkdir -p "$OUT"
cp "$PROFILE" "$APP/Contents/embedded.provisionprofile"
# App Store Connect rejects files with com.apple.quarantine (ITMS-91109), which
# downloaded files such as the icons can carry. Clear all extended attributes.
xattr -cr "$APP"

# Entitlements with this team's identifiers.
ENT="$OUT/entitlements.plist"
cp src-tauri/entitlements.appstore.plist "$ENT"
/usr/libexec/PlistBuddy -c "Add :com.apple.application-identifier string $TEAM_ID.$BUNDLE_ID" "$ENT"
/usr/libexec/PlistBuddy -c "Add :com.apple.developer.team-identifier string $TEAM_ID" "$ENT"

# Sign nested code first (inside out), then the app.
find "$APP/Contents" -type f \( -name "*.dylib" -o -name "*.so" \) -print0 |
  xargs -0 -I{} codesign --force --sign "$APP_IDENTITY" --timestamp=none {}
if [ -d "$APP/Contents/Frameworks" ]; then
  find "$APP/Contents/Frameworks" -maxdepth 1 -name "*.framework" -print0 |
    xargs -0 -I{} codesign --force --sign "$APP_IDENTITY" --timestamp=none {}
fi
codesign --force --sign "$APP_IDENTITY" --entitlements "$ENT" --timestamp=none "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

PKG="$OUT/Bowerly_${VERSION}_${BUILD_NUMBER}.pkg"
productbuild --component "$APP" /Applications --sign "$INSTALLER_IDENTITY" "$PKG"
echo "Built $PKG"

if [ "${UPLOAD:-0}" = 1 ]; then
  : "${ASC_KEY_ID:?set ASC_KEY_ID}" "${ASC_ISSUER_ID:?set ASC_ISSUER_ID}"
  xcrun altool --validate-app -f "$PKG" -t macos --apiKey "$ASC_KEY_ID" --apiIssuer "$ASC_ISSUER_ID"
  xcrun altool --upload-app -f "$PKG" -t macos --apiKey "$ASC_KEY_ID" --apiIssuer "$ASC_ISSUER_ID"
  echo "Uploaded. The build shows in App Store Connect → TestFlight after processing."
fi
