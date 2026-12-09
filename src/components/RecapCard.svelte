<script lang="ts">
  // A listening recap for the last 7 days or this year, as a picture to share.
  import { api, type Listening } from "../lib/api";
  import { CARD_W, canvas, background, cover, drawCover, font, fontsReady, footer, genColour, mainColour, text, wrap } from "../lib/cards";
  import { name, num, t } from "../lib/i18n.svelte";
  import { modal } from "../lib/state.svelte";
  import CardPreview from "./CardPreview.svelte";

  let { period }: { period: "week" | "year" } = $props();
  let png = $state<string | null>(null);
  let empty = $state(false);

  function range(): [number, number] {
    const now = new Date();
    const to = Math.floor(now.getTime() / 1000) + 60;
    if (period === "week") return [to - 7 * 86_400, to];
    return [Math.floor(new Date(now.getFullYear(), 0, 1).getTime() / 1000), to];
  }

  async function draw(d: Listening, userName: string) {
    await fontsReady();
    const topAlbum = d.top_albums[0]?.[0];
    const art = await cover(topAlbum?.cover_album_id);
    const colour = art ? mainColour(art) : (genColour(topAlbum?.cover_album_id, topAlbum?.name ?? "") ?? mainColour(null));
    const [c, g] = canvas();
    background(g, colour, art);
    const m = 72;
    g.fillStyle = "rgba(255,255,255,0.72)";
    font(g, 600, 30);
    const year = new Date().getFullYear();
    text(g, (period === "week" ? t("recap.labelWeek") : t("recap.labelYear", { year: String(year) })).toUpperCase(), m, 150);
    g.fillStyle = "#fff";
    font(g, 700, 68);
    const heading = userName
      ? t(period === "week" ? "recap.headingWeekName" : "recap.headingYearName", { name: userName })
      : t(period === "week" ? "recap.headingWeek" : "recap.headingYear");
    let y = 236;
    for (const l of wrap(g, heading, CARD_W - m * 2, 2)) {
      text(g, l, m, y);
      y += 78;
    }

    // The big numbers.
    const hours = d.ms / 3_600_000;
    const big = hours >= 1 ? num(Math.round(hours)) : num(Math.round(d.ms / 60_000));
    y += 70;
    font(g, 700, 150);
    g.fillStyle = "#fff";
    text(g, big, m, y + 60);
    const bw = g.measureText(big).width;
    font(g, 600, 40);
    g.fillStyle = "rgba(255,255,255,0.72)";
    text(g, hours >= 1 ? t("recap.hours") : t("recap.minutes"), m + bw + 20, y + 60);
    y += 130;
    font(g, 500, 32);
    text(g, `${num(d.plays)} ${t("recap.plays")}  ·  ${num(d.songs)} ${t("recap.songs")}  ·  ${num(d.artists)} ${t("recap.artists")}`, m, y);

    // Top artist, then the top songs.
    y += 90;
    const topArtist = d.top_artists[0];
    if (topArtist) {
      const aImg = await cover(topArtist.cover_album_id);
      drawCover(g, aImg, m, y, 120, 60, mainColour(aImg), true, { id: null, title: topArtist.name });
      g.fillStyle = "rgba(255,255,255,0.6)";
      font(g, 600, 24);
      text(g, t("recap.topArtist").toUpperCase(), m + 150, y + 48);
      g.fillStyle = "#fff";
      font(g, 700, 44);
      text(g, wrap(g, name(topArtist.name), CARD_W - m * 2 - 150, 1)[0] ?? "", m + 150, y + 98);
      y += 162;
    }
    g.fillStyle = "rgba(255,255,255,0.6)";
    font(g, 600, 24);
    text(g, t("recap.topSongs").toUpperCase(), m, y);
    y += 24;
    for (const [i, [tr, plays]] of d.top_songs.slice(0, 5).entries()) {
      const img = await cover(tr.album_id, tr.has_cover);
      drawCover(g, img, m + 52, y, 64, 10, mainColour(img), false, { id: tr.album_id, title: tr.album });
      g.fillStyle = "rgba(255,255,255,0.6)";
      font(g, 700, 30);
      text(g, String(i + 1), m, y + 44);
      g.fillStyle = "#fff";
      font(g, 600, 32);
      const w = CARD_W - m * 2 - 52 - 96 - 120;
      text(g, wrap(g, tr.title, w, 1)[0] ?? "", m + 140, y + 28);
      g.fillStyle = "rgba(255,255,255,0.65)";
      font(g, 500, 26);
      text(g, wrap(g, name(tr.artist), w, 1)[0] ?? "", m + 140, y + 60);
      font(g, 500, 26);
      g.textAlign = "right";
      g.fillText(t("recap.playsShort", { n: plays }), CARD_W - m, y + 44);
      g.textAlign = "left";
      y += 80;
    }
    await footer(g, "");
    png = c.toDataURL("image/png");
  }

  $effect(() => {
    const [from, to] = range();
    const offset = -new Date().getTimezoneOffset() * 60;
    Promise.all([api.listening(from, to, offset), api.appSettings()]).then(([d, s]) => {
      if (!d.plays) empty = true;
      else draw(d, s.user_name.trim());
    });
  });
  const fileName = $derived(`Yorify ${period === "week" ? "week" : new Date().getFullYear()} recap.png`);
</script>

<CardPreview
  title={t(period === "week" ? "recap.week" : "recap.year")}
  {png}
  {fileName}
  note={empty ? t("recap.empty") : ""}
  onclose={() => (modal.recap = null)}
/>
