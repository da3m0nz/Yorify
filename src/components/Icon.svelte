<script lang="ts">
  // A small built-in icon set (24×24, stroke based) so the app ships no icon font.
  const paths: Record<string, string> = {
    home: "M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z",
    album: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Zm0-6a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z",
    artist: "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8Zm-8 9a8 8 0 0 1 16 0",
    song: "M9 18V5l12-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0Zm12-2a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z",
    heart: "M12 20.5s-7.5-4.6-9.3-9.4C1.4 7.6 3.6 4 7.2 4c2 0 3.5 1.1 4.8 2.8C13.3 5.1 14.8 4 16.8 4c3.6 0 5.8 3.6 4.5 7.1-1.8 4.8-9.3 9.4-9.3 9.4Z",
    list: "M8 6h13M8 12h13M8 18h13M3.5 6h.01M3.5 12h.01M3.5 18h.01",
    plus: "M12 5v14M5 12h14",
    tree: "M4 4h6v4H4zM14 10h6v4h-6zM14 17h6v4h-6zM7 8v11h7M7 12h7",
    search: "M11 19a8 8 0 1 0 0-16 8 8 0 0 0 0 16Zm10 2-4.35-4.35",
    settings: "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm7.4-3a7.4 7.4 0 0 0-.1-1.2l2-1.6-2-3.4-2.4 1a7.6 7.6 0 0 0-2-1.2L14.5 3h-4l-.4 2.6a7.6 7.6 0 0 0-2 1.2l-2.4-1-2 3.4 2 1.6a7.4 7.4 0 0 0 0 2.4l-2 1.6 2 3.4 2.4-1a7.6 7.6 0 0 0 2 1.2l.4 2.6h4l.4-2.6a7.6 7.6 0 0 0 2-1.2l2.4 1 2-3.4-2-1.6c.1-.4.1-.8.1-1.2Z",
    shuffle: "M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5",
    repeat: "m17 2 4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 0 1-3 3H3",
    queue: "M3 6h12M3 12h12M3 18h8M17 14v7l5-3.5z",
    volume: "M11 5 6 9H2v6h4l5 4zM15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14",
    "volume-low": "M11 5 6 9H2v6h4l5 4zM15.5 8.5a5 5 0 0 1 0 7",
    mute: "M11 5 6 9H2v6h4l5 4zM22 9l-6 6M16 9l6 6",
    folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    trash: "M3 6h18M8 6V4h8v2M6 6l1 14h10l1-14",
    close: "M18 6 6 18M6 6l12 12",
    "chev-left": "m15 18-6-6 6-6",
    "chev-right": "m9 18 6-6-6-6",
    refresh: "M21 12a9 9 0 1 1-2.6-6.4M21 3v6h-6",
    more: "M5 12h.01M12 12h.01M19 12h.01",
    clock: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Zm0-13v4l3 2",
    lyrics: "M4 5h16v11H9l-5 4zM8 9h8M8 12.5h5",
    sliders: "M5 21v-6M5 11V3M12 21v-9M12 8V3M19 21v-4M19 13V3M2.5 15h5M9.5 8h5M16.5 17h5",
    sun: "M12 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10ZM12 1.5v2M12 20.5v2M3.5 12h-2M22.5 12h-2M5.1 5.1 6.5 6.5M17.5 17.5l1.4 1.4M5.1 18.9l1.4-1.4M17.5 6.5l1.4-1.4",
    check: "m5 12.5 4.5 4.5L19 7.5",
    mini: "M3 5h18v14H3zM12 12h7v5h-7z",
    moon: "M20.5 14.5A8.5 8.5 0 1 1 9.5 3.5a7 7 0 0 0 11 11Z",
    gauge: "M12 21a9 9 0 1 1 9-9M12 12l4-4",
    bookmark: "M6 3.5h12v17l-6-4.5-6 4.5Z",
  };
  const filled: Record<string, string> = {
    play: "M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5Z",
    pause: "M6 4h4v16H6zM14 4h4v16h-4z",
    next: "M5 4.8v14.4a1 1 0 0 0 1.5.86L17 13.8V19h2V5h-2v5.2L6.5 3.94A1 1 0 0 0 5 4.8Z",
    prev: "M19 4.8v14.4a1 1 0 0 1-1.5.86L7 13.8V19H5V5h2v5.2l10.5-6.26A1 1 0 0 1 19 4.8Z",
    "heart-fill": "M12 20.5s-7.5-4.6-9.3-9.4C1.4 7.6 3.6 4 7.2 4c2 0 3.5 1.1 4.8 2.8C13.3 5.1 14.8 4 16.8 4c3.6 0 5.8 3.6 4.5 7.1-1.8 4.8-9.3 9.4-9.3 9.4Z",
  };

  let { name, size = 20, stroke = 1.9 }: { name: string; size?: number; stroke?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={filled[name] ? "currentColor" : "none"}
  stroke={filled[name] ? "none" : "currentColor"}
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={filled[name] ?? paths[name] ?? ""} />
</svg>
