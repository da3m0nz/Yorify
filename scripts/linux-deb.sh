#!/bin/bash
# Builds the Yorify Debian/Ubuntu package from a release build (npm run tauri build).
#
#   scripts/linux-deb.sh VERSION OUT.deb
#
# YoRHa Software layout on Linux:
#   /opt/yorha-software/yorify/yorify     the app
#   /usr/bin/yorify                         link, so it runs from a terminal too
#   /usr/share/applications/yorify.desktop  menu entry
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION="${1:?version}"
OUT="${2:?output .deb}"
BIN="src-tauri/target/release/yorify"
[ -x "$BIN" ] || { echo "Build the app first: npm run tauri build" >&2; exit 1; }

ROOT="$(mktemp -d)"
trap 'rm -rf "$ROOT"' EXIT
APPDIR="$ROOT/opt/yorha-software/yorify"
install -Dm755 "$BIN" "$APPDIR/yorify"
# Mark the binary as coming from a .deb (as Tauri's own bundler does), so in-app
# updates download the .deb and install it with dpkg, not the AppImage.
perl -pi -e 's/__TAURI_BUNDLE_TYPE_VAR_(UNK|APP)/__TAURI_BUNDLE_TYPE_VAR_DEB/g' "$APPDIR/yorify"
grep -q __TAURI_BUNDLE_TYPE_VAR_DEB "$APPDIR/yorify" || { echo "No bundle type marker in $BIN" >&2; exit 1; }
mkdir -p "$ROOT/usr/bin"
ln -s /opt/yorha-software/yorify/yorify "$ROOT/usr/bin/yorify"
for size in 32x32 128x128; do
  install -Dm644 "src-tauri/icons/$size.png" "$ROOT/usr/share/icons/hicolor/$size/apps/yorify.png"
done
install -Dm644 src-tauri/icons/128x128@2x.png "$ROOT/usr/share/icons/hicolor/256x256/apps/yorify.png"
install -Dm644 /dev/stdin "$ROOT/usr/share/applications/yorify.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Yorify
GenericName=Music Player
Comment=A fast, beautiful player for your own music
Exec=yorify
Icon=yorify
StartupWMClass=yorify
Categories=AudioVideo;Audio;Player;Music;
Keywords=music;player;flac;library;lyrics;equalizer;
Terminal=false
EOF

mkdir -p "$ROOT/DEBIAN"
cat > "$ROOT/DEBIAN/control" <<EOF
Package: yorify
Version: $VERSION
Section: sound
Priority: optional
Architecture: amd64
Maintainer: YoRHa Software <https://github.com/da3m0nz>
Homepage: https://github.com/da3m0nz/Yorify
Installed-Size: $(du -ks "$ROOT" | cut -f1)
Depends: libwebkit2gtk-4.1-0, libgtk-3-0, libasound2t64 | libasound2, libayatana-appindicator3-1 | libappindicator3-1
Description: A fast, beautiful player for your own music
 Yorify plays the music on your computer in full quality, with albums,
 artists, search, playlists, synced lyrics, an equalizer, gapless playback
 and media keys. Made by YoRHa Software.
EOF
# Remove the empty YoRHa Software folder when the last app is removed.
cat > "$ROOT/DEBIAN/postrm" <<'EOF'
#!/bin/sh
rmdir /opt/yorha-software 2>/dev/null || true
EOF
chmod 755 "$ROOT/DEBIAN/postrm"

mkdir -p "$(dirname "$OUT")"
dpkg-deb --root-owner-group --build "$ROOT" "$OUT"
