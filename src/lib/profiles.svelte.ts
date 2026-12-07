// Profiles: separate libraries (see src-tauri/src/profiles.rs).
import { api, type Profiles } from "./api";
import { t } from "./i18n.svelte";
import { ask, confirmAction, toast } from "./state.svelte";

export const profiles = $state<{ p: Profiles | null }>({ p: null });

export async function loadProfiles() {
  profiles.p = await api.profiles();
}

// Open playlist tabs name playlists of one library: keep them per profile.
const TABS = "playlistTabs";

export async function switchProfile(id: string) {
  const current = profiles.p?.current;
  if (!current || id === current) return;
  localStorage.setItem(`${TABS}@${current}`, localStorage.getItem(TABS) ?? "[]");
  localStorage.setItem(TABS, localStorage.getItem(`${TABS}@${id}`) ?? "[]");
  try {
    await api.switchProfile(id);
  } catch (e) {
    toast(String(e));
  }
}

export async function newProfile() {
  const name = await ask(t("profiles.new"), "", t("action.create"));
  if (!name) return;
  try {
    const p = await api.createProfile(name);
    await loadProfiles();
    if (await confirmAction(t("profiles.switchTitle", { name: p.name }), t("profiles.switchText"), t("profiles.switch"))) {
      await switchProfile(p.id);
    }
  } catch (e) {
    toast(String(e));
  }
}

export async function renameProfile(id: string, old: string) {
  const name = await ask(t("action.rename"), old);
  if (!name) return;
  try {
    await api.renameProfile(id, name);
    await loadProfiles();
  } catch (e) {
    toast(String(e));
  }
}

export async function deleteProfile(id: string, name: string) {
  if (!(await confirmAction(t("profiles.deleteTitle", { name }), t("profiles.deleteText")))) return;
  try {
    await api.deleteProfile(id);
    localStorage.removeItem(`${TABS}@${id}`);
    await loadProfiles();
  } catch (e) {
    toast(String(e));
  }
}
