// Mixes made from listening history, shared by Home and the mix page.
import { api, type Mix } from "./api";
import { t } from "./i18n.svelte";
import { player, toast } from "./state.svelte";

export const mixes = $state<{ list: Mix[] | null }>({ list: null });

let loading: Promise<void> | null = null;
export function loadMixes(force = false): Promise<void> {
  if (loading && !force) return loading;
  loading = api.mixes().then(
    (l) => void (mixes.list = l),
    () => void (mixes.list = mixes.list ?? []),
  );
  return loading;
}

/** Plays a radio: a song or an artist, then similar songs. */
export async function startRadio(from: { song: number } | { artist: string }) {
  const ids = "song" in from ? await api.songRadio(from.song) : await api.artistRadio(from.artist);
  if (ids.length > 1) player.playIds(ids);
  else toast(t("radio.none"));
}
