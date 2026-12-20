<script lang="ts">
  // Icons from Phosphor (MIT, phosphoricons.com), inlined at build time so the
  // app ships no icon font. Regular weight for chrome, fill for playback.
  import i0 from "@phosphor-icons/core/assets/regular/house.svg?raw";
  import i1 from "@phosphor-icons/core/assets/regular/vinyl-record.svg?raw";
  import i2 from "@phosphor-icons/core/assets/regular/microphone-stage.svg?raw";
  import i3 from "@phosphor-icons/core/assets/regular/music-note.svg?raw";
  import i4 from "@phosphor-icons/core/assets/regular/heart.svg?raw";
  import i5 from "@phosphor-icons/core/assets/fill/heart-fill.svg?raw";
  import i6 from "@phosphor-icons/core/assets/regular/list-bullets.svg?raw";
  import i7 from "@phosphor-icons/core/assets/regular/playlist.svg?raw";
  import i8 from "@phosphor-icons/core/assets/regular/plus.svg?raw";
  import i9 from "@phosphor-icons/core/assets/regular/tree-structure.svg?raw";
  import i10 from "@phosphor-icons/core/assets/regular/magnifying-glass.svg?raw";
  import i11 from "@phosphor-icons/core/assets/regular/gear-six.svg?raw";
  import i12 from "@phosphor-icons/core/assets/bold/shuffle-bold.svg?raw";
  import i13 from "@phosphor-icons/core/assets/bold/repeat-bold.svg?raw";
  import i14 from "@phosphor-icons/core/assets/bold/repeat-once-bold.svg?raw";
  import i15 from "@phosphor-icons/core/assets/regular/queue.svg?raw";
  import i16 from "@phosphor-icons/core/assets/fill/speaker-high-fill.svg?raw";
  import i17 from "@phosphor-icons/core/assets/fill/speaker-low-fill.svg?raw";
  import i18 from "@phosphor-icons/core/assets/fill/speaker-x-fill.svg?raw";
  import i19 from "@phosphor-icons/core/assets/regular/folder-simple.svg?raw";
  import i20 from "@phosphor-icons/core/assets/regular/trash.svg?raw";
  import i21 from "@phosphor-icons/core/assets/bold/x-bold.svg?raw";
  import i22 from "@phosphor-icons/core/assets/bold/caret-left-bold.svg?raw";
  import i23 from "@phosphor-icons/core/assets/bold/caret-right-bold.svg?raw";
  import i24 from "@phosphor-icons/core/assets/regular/arrows-clockwise.svg?raw";
  import i25 from "@phosphor-icons/core/assets/bold/dots-three-bold.svg?raw";
  import i26 from "@phosphor-icons/core/assets/regular/clock.svg?raw";
  import i27 from "@phosphor-icons/core/assets/regular/quotes.svg?raw";
  import i28 from "@phosphor-icons/core/assets/regular/sliders-horizontal.svg?raw";
  import i29 from "@phosphor-icons/core/assets/regular/sun.svg?raw";
  import i30 from "@phosphor-icons/core/assets/bold/check-bold.svg?raw";
  import i31 from "@phosphor-icons/core/assets/regular/picture-in-picture.svg?raw";
  import i32 from "@phosphor-icons/core/assets/regular/moon.svg?raw";
  import i33 from "@phosphor-icons/core/assets/regular/gauge.svg?raw";
  import i34 from "@phosphor-icons/core/assets/regular/bookmark-simple.svg?raw";
  import i35 from "@phosphor-icons/core/assets/fill/play-fill.svg?raw";
  import i36 from "@phosphor-icons/core/assets/fill/pause-fill.svg?raw";
  import i37 from "@phosphor-icons/core/assets/fill/skip-forward-fill.svg?raw";
  import i38 from "@phosphor-icons/core/assets/fill/skip-back-fill.svg?raw";
  import i39 from "@phosphor-icons/core/assets/regular/push-pin.svg?raw";
  import i40 from "@phosphor-icons/core/assets/fill/push-pin-fill.svg?raw";
  import i41 from "@phosphor-icons/core/assets/regular/arrows-out-simple.svg?raw";
  import i42 from "@phosphor-icons/core/assets/regular/arrows-in-simple.svg?raw";
  import i43 from "@phosphor-icons/core/assets/regular/chart-bar.svg?raw";
  import i44 from "@phosphor-icons/core/assets/regular/sparkle.svg?raw";
  import i45 from "@phosphor-icons/core/assets/regular/squares-four.svg?raw";
  import i46 from "@phosphor-icons/core/assets/regular/rows.svg?raw";
  import i47 from "@phosphor-icons/core/assets/regular/waveform.svg?raw";
  import i48 from "@phosphor-icons/core/assets/regular/app-window.svg?raw";
  import i49 from "@phosphor-icons/core/assets/regular/disc.svg?raw";
  import i50 from "@phosphor-icons/core/assets/bold/minus-bold.svg?raw";

  import i51 from "@phosphor-icons/core/assets/regular/pencil-simple.svg?raw";
  import i52 from "@phosphor-icons/core/assets/regular/headphones.svg?raw";
  import i53 from "@phosphor-icons/core/assets/regular/fingerprint.svg?raw";
  import i54 from "@phosphor-icons/core/assets/regular/eject.svg?raw";
  import i55 from "@phosphor-icons/core/assets/regular/corners-out.svg?raw";
  import i56 from "@phosphor-icons/core/assets/regular/user-circle.svg?raw";
  import i57 from "@phosphor-icons/core/assets/regular/download-simple.svg?raw";
  import i58 from "@phosphor-icons/core/assets/regular/upload-simple.svg?raw";
  import i59 from "@phosphor-icons/core/assets/regular/screencast.svg?raw";
  import i60 from "@phosphor-icons/core/assets/regular/speaker-hifi.svg?raw";
  import i61 from "@phosphor-icons/core/assets/regular/airplay.svg?raw";
  import i62 from "@phosphor-icons/core/assets/regular/television-simple.svg?raw";
  import i63 from "@phosphor-icons/core/assets/regular/laptop.svg?raw";
  import i64 from "@phosphor-icons/core/assets/regular/share-network.svg?raw";
  import i65 from "@phosphor-icons/core/assets/bold/caret-up-bold.svg?raw";
  import i66 from "@phosphor-icons/core/assets/bold/caret-down-bold.svg?raw";
  import i67 from "@phosphor-icons/core/assets/regular/radio.svg?raw";
  import i68 from "@phosphor-icons/core/assets/regular/image.svg?raw";
  import i69 from "@phosphor-icons/core/assets/regular/confetti.svg?raw";
  import i70 from "@phosphor-icons/core/assets/regular/globe.svg?raw";
  import i71 from "@phosphor-icons/core/assets/regular/bell-simple.svg?raw";
  import i72 from "@phosphor-icons/core/assets/regular/file-arrow-up.svg?raw";
  const svgs: Record<string, string> = {
    "home": i0,
    "album": i1,
    "artist": i2,
    "song": i3,
    "heart": i4,
    "heart-fill": i5,
    "list": i6,
    "playlist": i7,
    "plus": i8,
    "tree": i9,
    "search": i10,
    "settings": i11,
    "shuffle": i12,
    "repeat": i13,
    "repeat-one": i14,
    "queue": i15,
    "volume": i16,
    "volume-low": i17,
    "mute": i18,
    "folder": i19,
    "trash": i20,
    "close": i21,
    "chev-left": i22,
    "chev-right": i23,
    "refresh": i24,
    "more": i25,
    "clock": i26,
    "lyrics": i27,
    "sliders": i28,
    "sun": i29,
    "check": i30,
    "mini": i31,
    "moon": i32,
    "gauge": i33,
    "bookmark": i34,
    "play": i35,
    "pause": i36,
    "next": i37,
    "prev": i38,
    "pin": i39,
    "pin-fill": i40,
    "expand": i41,
    "collapse": i42,
    "stats": i43,
    "sparkle": i44,
    "grid": i45,
    "bars": i46,
    "waveform": i47,
    "app": i48,
    "disc": i49,
    "minus": i50,
    "pencil": i51,
    "headphones": i52,
    "fingerprint": i53,
    "eject": i54,
    "fullscreen": i55,
    "profile": i56,
    "download": i57,
    "upload": i58,
    "cast": i59,
    "speaker": i60,
    "airplay": i61,
    "tv": i62,
    "computer": i63,
    "share": i64,
    "chev-up": i65,
    "chev-down": i66,
    "radio": i67,
    "image": i68,
    "confetti": i69,
    "globe": i70,
    "bell": i71,
    "import": i72,
  };
  // Only the drawing: the size and colour come from here.
  const inner = (raw: string) => raw.replace(/^<svg[^>]*>/, "").replace(/<\/svg>\s*$/, "");
  const shapes: Record<string, string> = Object.fromEntries(Object.entries(svgs).map(([k, v]) => [k, inner(v)]));

  let { name, size = 20 }: { name: string; size?: number; stroke?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 256 256" fill="currentColor" aria-hidden="true">{@html shapes[name] ?? ""}</svg>

<style>
  svg {
    flex-shrink: 0;
  }
</style>
