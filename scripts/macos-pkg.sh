#!/bin/bash
# Builds the YoRHa Software macOS installer (.pkg), shared by every YoRHa Software app.
#
#   macos-pkg.sh APP VERSION BACKGROUND OUT
#
#   APP         path to the built .app bundle (its name is the product name)
#   VERSION     version number, for example 1.2.1
#   BACKGROUND  installer-background.png (YoRHa Software artwork); a sibling
#               installer-background-dark.png is used in dark mode
#   OUT         the .pkg to write
#
# The app goes to /Applications/YoRHa Software/<App>.app. A copy that an earlier
# version (or a drag-and-drop install) put straight in /Applications is removed,
# so there is only ever one copy. Needs macOS (pkgbuild, productbuild).
set -euo pipefail

APP="${1:?app bundle}"
VERSION="${2:?version}"
BACKGROUND="${3:?background image}"
OUT="${4:?output .pkg}"

NAME="$(basename "$APP" .app)"
BUNDLE_ID="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/Contents/Info.plist")"
FOLDER="YoRHa Software"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# Payload: /Applications/YoRHa Software/<App>.app
mkdir -p "$WORK/root/$FOLDER" "$WORK/scripts" "$WORK/resources"
ditto "$APP" "$WORK/root/$FOLDER/$NAME.app"
# Apple Silicon only runs signed code: without a paid certificate, sign it ad hoc (free).
codesign --verify --deep "$APP" 2>/dev/null || codesign --force --deep --sign - "$WORK/root/$FOLDER/$NAME.app"

# Keep the app where we put it: without this, Installer "updates" a copy it finds elsewhere.
pkgbuild --analyze --root "$WORK/root" "$WORK/component.plist"
/usr/libexec/PlistBuddy -c 'Set :0:BundleIsRelocatable false' "$WORK/component.plist"

cat > "$WORK/scripts/postinstall" <<EOF
#!/bin/bash
# Remove an older copy installed straight into /Applications.
old="/Applications/$NAME.app"
if [ -d "\$old" ] && [ "\$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "\$old/Contents/Info.plist" 2>/dev/null)" = "$BUNDLE_ID" ]; then
  rm -rf "\$old"
fi
exit 0
EOF
chmod +x "$WORK/scripts/postinstall"

pkgbuild --root "$WORK/root" --component-plist "$WORK/component.plist" \
  --install-location /Applications --scripts "$WORK/scripts" \
  --identifier "$BUNDLE_ID.pkg" --version "$VERSION" "$WORK/app.pkg"

# Installer pages: same wording and look for every YoRHa Software app.
cp "$BACKGROUND" "$WORK/resources/background.png"
DARK="${BACKGROUND%.png}-dark.png"
cp "$( [ -f "$DARK" ] && echo "$DARK" || echo "$BACKGROUND" )" "$WORK/resources/background-dark.png"
style='<style>body{font-family:Inter,-apple-system,sans-serif;font-size:13px;line-height:1.5;color:#1F1E1C}h1{font-size:20px;font-weight:600;margin:0 0 8px}p{margin:0 0 10px}.mute{color:#6E6D66}.rule{width:32px;height:2px;background:#E0A23B;margin:14px 0}@media (prefers-color-scheme:dark){body{color:#F2F1EC}.mute{color:#A0A098}}</style>'
cat > "$WORK/resources/welcome.html" <<EOF
<!DOCTYPE html><html><head><meta charset="utf-8">$style</head><body>
<h1>$NAME $VERSION</h1>
<p>This installs $NAME in the <b>$FOLDER</b> folder in Applications.</p>
<div class="rule"></div>
<p class="mute">$NAME is free and open source, so it isn’t signed with a paid Apple certificate. That is why macOS asked you to confirm before opening this installer.</p>
</body></html>
EOF
cat > "$WORK/resources/conclusion.html" <<EOF
<!DOCTYPE html><html><head><meta charset="utf-8">$style</head><body>
<h1>$NAME is installed</h1>
<p>Open it from <b>Applications → $FOLDER</b>, or from Launchpad.</p>
<div class="rule"></div>
<p class="mute">Made by YoRHa Software.</p>
</body></html>
EOF
cat > "$WORK/distribution.xml" <<EOF
<?xml version="1.0" encoding="utf-8"?>
<installer-gui-script minSpecVersion="2">
  <title>$NAME</title>
  <background file="background.png" alignment="bottomleft" scaling="proportional"/>
  <background-darkAqua file="background-dark.png" alignment="bottomleft" scaling="proportional"/>
  <welcome file="welcome.html" mime-type="text/html"/>
  <conclusion file="conclusion.html" mime-type="text/html"/>
  <options customize="never" require-scripts="false" hostArchitectures="arm64,x86_64"/>
  <domains enable_anywhere="false" enable_currentUserHome="false" enable_localSystem="true"/>
  <choices-outline><line choice="app"/></choices-outline>
  <choice id="app" title="$NAME" visible="false"><pkg-ref id="$BUNDLE_ID.pkg"/></choice>
  <pkg-ref id="$BUNDLE_ID.pkg" version="$VERSION" onConclusion="none">app.pkg</pkg-ref>
</installer-gui-script>
EOF

mkdir -p "$(dirname "$OUT")"
productbuild --distribution "$WORK/distribution.xml" --resources "$WORK/resources" \
  --package-path "$WORK" "$OUT"
echo "Built $OUT"
