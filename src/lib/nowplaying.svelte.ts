// What every player surface shows besides the song: its waveform and the colour
// of its artwork. Fetched once per song by `followNowPlaying` (called by the
// main window and the mini player).
import { api } from "./api";
import { player, prefs } from "./state.svelte";
import { setArtColor } from "./theme.svelte";

export const extras = $state<{ wave: number[] | null }>({ wave: null });

export function followNowPlaying() {
  $effect(() => {
    const id = player.track?.id;
    extras.wave = null;
    if (id == null || !prefs.wave) return;
    // Wait a moment: skipping through songs shouldn't decode each one.
    const timer = setTimeout(() => {
      api.waveform(id).then((w) => {
        if (player.track?.id === id) extras.wave = w;
      });
    }, 400);
    return () => clearTimeout(timer);
  });
  $effect(() => {
    const album = player.track?.album_id;
    if (album == null) return void setArtColor(null);
    api.album(album).then((d) => {
      if (player.track?.album_id === album) setArtColor(d?.album.color ?? null);
    });
  });
}
