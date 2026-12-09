import { getVersion } from "@tauri-apps/api/app";
import { api } from "./api";
import { modal } from "./state.svelte";

// Release notes bundled with the app (docs/releases/vX.Y.Z.md).
const files = import.meta.glob("../../docs/releases/*.md", { query: "?raw", import: "default" }) as Record<
  string,
  () => Promise<string>
>;

/** The notes for a version, or null when there are none. */
export async function notesFor(version: string): Promise<string | null> {
  const load = files[`../../docs/releases/v${version}.md`];
  return load ? await load() : null;
}

const SEEN = "seenVersion";

/** Shows What's New once after Yorify was updated. A new install starts quietly. */
export async function showWhatsNewOnce() {
  const version = await getVersion();
  const seen = localStorage.getItem(SEEN);
  localStorage.setItem(SEEN, version);
  if (seen === version) return;
  // Versions before 1.6 didn't remember the version: an existing library means an update.
  const updated = seen != null || (await api.stats().catch(() => null))?.tracks;
  if (updated && (await notesFor(version))) modal.whatsNew = version;
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const inline = (s: string) =>
  esc(s)
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\[([^\]]+)\]\((https:[^)\s]+)\)/g, "$1");

/** The small part of Markdown that release notes use, as HTML. */
export function markdown(md: string): string {
  const out: string[] = [];
  let list = false;
  for (const raw of md.replace(/‏/g, "").split("\n")) {
    const line = raw.trim();
    const item = line.match(/^[-*] (.*)$/);
    if (list && !item) {
      out.push("</ul>");
      list = false;
    }
    if (!line) continue;
    if (item) {
      if (!list) out.push("<ul>");
      list = true;
      out.push(`<li>${inline(item[1])}</li>`);
    } else if (line.startsWith("#")) {
      // The "## Yorify X.Y.Z" heading is the dialog's title.
      if (!/^##? Yorify /.test(line)) out.push(`<h3>${inline(line.replace(/^#+\s*/, ""))}</h3>`);
    } else out.push(`<p>${inline(line)}</p>`);
  }
  if (list) out.push("</ul>");
  return out.join("");
}
