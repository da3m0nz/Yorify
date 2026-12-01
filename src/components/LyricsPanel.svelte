<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import LyricsView from "./LyricsView.svelte";
  import SidePanel from "./SidePanel.svelte";
</script>

<SidePanel title={t("player.lyrics")}>
  <LyricsView />
</SidePanel>
