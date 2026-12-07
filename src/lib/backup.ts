// Backing up and restoring the library (see src-tauri/src/backup.rs).
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { api } from "./api";
import { t } from "./i18n.svelte";
import { confirmAction, library, toast } from "./state.svelte";

/** The interface's own choices (theme, layout…), as this window stores them. */
export function interfaceState(): Record<string, string> {
  const out: Record<string, string> = {};
  for (let i = 0; i < localStorage.length; i++) {
    const k = localStorage.key(i);
    if (k) out[k] = localStorage.getItem(k) ?? "";
  }
  return out;
}

/** Keeps the interface's choices with the library, for automatic backups. */
export function rememberInterface() {
  api.rememberInterface(interfaceState()).catch(() => {});
}

export async function createBackup() {
  const path = await save({ defaultPath: await api.backupFileName(), filters: [{ name: t("backup.file"), extensions: ["zip"] }] });
  if (!path) return;
  try {
    const r = await api.createBackup(path, interfaceState());
    toast(t("backup.saved", { n: r.songs, p: r.playlists }));
  } catch (e) {
    toast(String(e));
  }
}

const RESTORED = "restoredMessage";

export async function restoreBackup() {
  const path = await open({ multiple: false, filters: [{ name: t("backup.file"), extensions: ["zip"] }] });
  if (typeof path !== "string") return;
  if (!(await confirmAction(t("backup.restoreTitle"), t("backup.restoreText"), t("backup.restore")))) return;
  try {
    const r = await api.restoreBackup(path, true);
    const s = r.summary;
    // The window starts again with the restored choices.
    for (const [k, v] of Object.entries(r.interface)) localStorage.setItem(k, v);
    sessionStorage.setItem(
      RESTORED,
      s.waiting ? t("backup.restoredWaiting", { n: s.matched, w: s.waiting }) : t("backup.restored", { n: s.matched, p: s.playlists }),
    );
    location.reload();
  } catch (e) {
    toast(String(e));
  }
}

/** Called once by the main window. */
export function followBackups() {
  const msg = sessionStorage.getItem(RESTORED);
  if (msg) {
    sessionStorage.removeItem(RESTORED);
    setTimeout(() => toast(msg), 600);
  }
  rememberInterface();
  listen<number>("backup-matched", (e) => {
    toast(t("backup.matched", { n: e.payload }));
    library.version++;
  });
}
