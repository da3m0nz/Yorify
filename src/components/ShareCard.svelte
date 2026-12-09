<script lang="ts">
  // A picture of a song (and a few lyric lines) to share, saved as PNG.
  import { api, type Track } from "../lib/api";
  import { CARD_W, canvas, background, cover, drawCover, font, fontsReady, footer, genColour, isRtl, mainColour, text, wrap } from "../lib/cards";
  import { name, t } from "../lib/i18n.svelte";
  import { modal } from "../lib/state.svelte";
  import CardPreview from "./CardPreview.svelte";

  let { trackId, lines }: { trackId: number; lines: string[] } = $props();
  let png = $state<string | null>(null);
  let fileName = $state("Yorify.png");

  async function draw(tr: Track, userName: string) {
    await fontsReady();
    const art = await cover(tr.album_id, tr.has_cover);
    const colour = art ? mainColour(art) : (genColour(tr.album_id, tr.album) ?? mainColour(null));
    const gen = { id: tr.album_id, title: tr.album };
    const [c, g] = canvas();
    background(g, colour, art);
    const artist = name(tr.artist);
    const m = 72;
    const width = CARD_W - m * 2;
    if (!lines.length) {
      const size = 760;
      drawCover(g, art, (CARD_W - size) / 2, 140, size, 36, colour, false, gen);
      g.fillStyle = "#fff";
      font(g, 700, 60);
      let y = 1010;
      for (const l of wrap(g, tr.title, width, 2)) {
        text(g, l, CARD_W / 2, y, "center");
        y += 70;
      }
      g.fillStyle = "rgba(255,255,255,0.72)";
      font(g, 500, 40);
      text(g, wrap(g, artist, width, 1)[0] ?? "", CARD_W / 2, y + 4, "center");
    } else {
      const size = 168;
      drawCover(g, art, m, 112, size, 20, colour, false, gen);
      g.fillStyle = "#fff";
      font(g, 700, 44);
      text(g, wrap(g, tr.title, width - size - 32, 1)[0] ?? "", m + size + 32, 186);
      g.fillStyle = "rgba(255,255,255,0.72)";
      font(g, 500, 34);
      text(g, wrap(g, artist, width - size - 32, 1)[0] ?? "", m + size + 32, 238);
      // The biggest size at which every line fits between the header and the footer.
      const top = 400;
      const bottom = 1150;
      let fs = 72;
      let wrapped: string[][] = [];
      for (; fs >= 36; fs -= 4) {
        font(g, 700, fs);
        wrapped = lines.map((l) => wrap(g, l, width, 4));
        const h = wrapped.reduce((n, w) => n + w.length, 0) * fs * 1.22 + (lines.length - 1) * fs * 0.45;
        if (h <= bottom - top) break;
      }
      g.fillStyle = "#fff";
      let y = top + fs;
      for (const w of wrapped) {
        for (const l of w) {
          // Persian lines sit on the right, as they are read.
          if (isRtl(l)) text(g, l, CARD_W - m, y, "right");
          else text(g, l, m, y);
          y += fs * 1.22;
        }
        y += fs * 0.45;
      }
    }
    await footer(g, userName ? t("share.listening", { name: userName }) : t("share.nowPlaying"));
    png = c.toDataURL("image/png");
    fileName = `${tr.title} - ${artist}`.replace(/[\\/:*?"<>|]+/g, " ").slice(0, 80) + ".png";
  }

  $effect(() => {
    Promise.all([api.tracks([trackId]), api.appSettings()]).then(([[tr], s]) => tr && draw(tr, s.user_name.trim()));
  });
</script>

<CardPreview title={lines.length ? t("share.linesTitle") : t("share.song")} {png} {fileName} onclose={() => (modal.share = null)} />
