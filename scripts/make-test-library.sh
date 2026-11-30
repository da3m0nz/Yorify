#!/usr/bin/env bash
# Generates a small library covering every supported format and the tricky
# cases (multi-disc folders, compilations, Persian tags, embedded and folder
# artwork, untagged files). Used by src-tauri/tests/library.rs:
#   scripts/make-test-library.sh /tmp/yorify-lib
#   YORIFY_TEST_LIB=/tmp/yorify-lib cargo test --manifest-path src-tauri/Cargo.toml
set -euo pipefail
L="${1:?usage: $0 <output-dir>}"
rm -rf "$L"
mkdir -p "$L/Pink Floyd/The Wall/CD1" "$L/Pink Floyd/The Wall/CD2" "$L/Shajarian/Bidad" "$L/Misc/NoTags" "$L/Comp/A" "$L/Comp/B"
ff() { ffmpeg -nostdin -loglevel error -y "$@"; }
ff -f lavfi -i "color=c=0x3355aa:s=800x800,format=rgb24" -frames:v 1 "$L/cover_src.jpg"
ff -f lavfi -i "color=c=0xcc6622:s=600x600" -frames:v 1 "$L/Shajarian/Bidad/cover.jpg"
for d in 1 2; do for t in 1 2; do
  ff -f lavfi -i "sine=frequency=$((200*t+d*50)):duration=4" -i "$L/cover_src.jpg" -map 0:a -map 1:v \
    -c:a flac -sample_fmt s32 -ar 96000 -disposition:v attached_pic \
    -metadata title="Track $d-$t" -metadata artist="Pink Floyd" -metadata album="The Wall" \
    -metadata track=$t -metadata disc=$d -metadata date=1979 -metadata genre=Rock \
    "$L/Pink Floyd/The Wall/CD$d/0$t.flac"
done; done
rm "$L/cover_src.jpg"
for t in 1 2 3; do
  ff -f lavfi -i "sine=frequency=$((300+t*40)):duration=3" -c:a libmp3lame -b:a 192k -id3v2_version 3 \
    -metadata title="بیداد $t" -metadata artist="محمدرضا شجریان" -metadata album="بیداد" \
    -metadata track=$t -metadata date=1985 "$L/Shajarian/Bidad/0$t.mp3"
done
ff -f lavfi -i "sine=frequency=500:duration=2" -c:a pcm_s16le "$L/Misc/NoTags/mystery song.wav"
ff -f lavfi -i "sine=frequency=600:duration=2" -c:a aac -metadata title="Hit One" -metadata artist="Artist A" \
  -metadata album_artist="Various Artists" -metadata album="Now Hits" "$L/Comp/A/1.m4a"
ff -f lavfi -i "sine=frequency=700:duration=2" -c:a libvorbis -metadata title="Hit Two" -metadata artist="Artist B" \
  -metadata ALBUMARTIST="Various Artists" -metadata album="Now Hits" "$L/Comp/B/2.ogg"
echo "not audio" > "$L/Misc/readme.txt"
echo "Test library written to $L"
