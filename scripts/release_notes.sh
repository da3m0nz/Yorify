#!/bin/bash
# Prints the release notes for a tag, for GitHub Releases.
#
#   scripts/release_notes.sh v1.0.0
#
# Each version's notes are in docs/releases/<tag>.md. They go inside the shared
# YoRHa Software template (.github/RELEASE_TEMPLATE.md: download table and
# installation notice). Persian lines get a right-to-left mark (scripts/rtl.py) so
# GitHub shows them right to left.
set -euo pipefail
cd "$(dirname "$0")/.."
tag="${1:?tag, for example v1.0.0}"
notes="docs/releases/$tag.md"
[ -f "$notes" ] || { echo "Missing $notes: write this version's notes there first." >&2; exit 1; }
sed "s/TAG/$tag/g" .github/RELEASE_TEMPLATE.md |
  awk -v f="$notes" '/<!-- Edit before publishing. -->/{while((getline l<f)>0)if(!(n++==0&&l~/^## /))print l;next}1' |
  python3 scripts/rtl.py -
