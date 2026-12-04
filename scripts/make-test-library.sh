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
# More formats: WavPack (24-bit/96 kHz), Opus, APE (a real Monkey's Audio file from the
# ape-decoder test suite, MIT/Apache) and DSF (DSD64, written below with an ID3v2 tag).
mkdir -p "$L/Format Test/Formats" "$L/Misc/APE"
ff -f lavfi -i "sine=frequency=880:duration=3:sample_rate=96000" -c:a wavpack -sample_fmt s32p -bits_per_raw_sample 24 \
  -metadata title="WavPack Song" -metadata artist="Format Test" -metadata album="Formats" -metadata track=1 \
  "$L/Format Test/Formats/01.wv"
ff -f lavfi -i "sine=frequency=660:duration=3" -c:a libopus -b:a 96k \
  -metadata title="Opus Song" -metadata artist="Format Test" -metadata album="Formats" -metadata track=2 \
  "$L/Format Test/Formats/02.opus"
cp "$(dirname "$0")/../src-tauri/tests/fixtures/sine-16bit.ape" "$L/Misc/APE/sine.ape"
python3 - "$L/Format Test/Formats/03.dsf" <<'PY'
import math, struct, sys
rate, secs, freq = 2822400, 1.5, 1000.0
n = int(rate * secs) // 8 * 8
bits = bytearray(n // 8)
acc, w = 0.0, 2 * math.pi * freq / rate
for i in range(n):  # first-order sigma-delta modulator
    x = 0.5 * math.sin(w * i)
    y = 1.0 if acc >= 0 else -1.0
    acc += x - y
    if y > 0:
        bits[i >> 3] |= 1 << (i & 7)  # DSF: least significant bit first
block = 4096
per_ch = len(bits)
groups = -(-per_ch // block)
data = bytearray()
for g in range(groups):
    for _ in range(2):  # the same signal on both channels
        chunk = bits[g * block:(g + 1) * block]
        data += chunk + bytes(block - len(chunk))
def frame(fid, text):
    body = b"\x03" + text.encode()
    return fid + struct.pack(">I", len(body)) + b"\x00\x00" + body
frames = frame(b"TIT2", "DSD Song") + frame(b"TPE1", "Format Test") + frame(b"TALB", "Formats") + frame(b"TRCK", "3")
size = len(frames)
syncsafe = bytes([(size >> 21) & 127, (size >> 14) & 127, (size >> 7) & 127, size & 127])
id3 = b"ID3\x04\x00\x00" + syncsafe + frames
meta_off = 28 + 52 + 12 + len(data)
total = meta_off + len(id3)
out = b"DSD " + struct.pack("<QQQ", 28, total, meta_off)
out += b"fmt " + struct.pack("<QIIIIIIQII", 52, 1, 0, 2, 2, rate, 1, per_ch * 8, block, 0)
out += b"data" + struct.pack("<Q", 12 + len(data)) + bytes(data) + id3
open(sys.argv[1], "wb").write(out)
PY
echo "not audio" > "$L/Misc/readme.txt"
echo "Test library written to $L"
