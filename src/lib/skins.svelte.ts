// Skins: colour and corner-radius values from .json files in Yorify's skins folder.
// The values were checked when the files were read; they are checked again here.

import { api, type Skin } from "./api";

export const skins = $state<{ list: Skin[]; problems: [string, string][]; folder: string; current: string }>({
  list: [],
  problems: [],
  folder: "",
  current: localStorage.getItem("skin") || "",
});

const safe = (vars: Record<string, string>) =>
  Object.entries(vars)
    .filter(([k, v]) => /^--[a-z0-9-]+$/.test(k) && !/[;{}<>\\"']/.test(v))
    .map(([k, v]) => `${k}:${v};`)
    .join("");

function apply() {
  let el = document.getElementById("yorify-skin") as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement("style");
    el.id = "yorify-skin";
    document.head.appendChild(el);
  }
  const s = skins.list.find((x) => x.id === skins.current);
  // Same selectors as app.css and later in the page, so the skin's values win.
  el.textContent = s ? `:root{${safe(s.light)}}:root[data-theme="dark"]{${safe(s.dark)}}` : "";
}

export async function loadSkins() {
  const r = await api.skins();
  skins.list = r.skins;
  skins.problems = r.problems;
  skins.folder = r.folder;
  if (skins.current && !r.skins.some((s) => s.id === skins.current)) skins.current = "";
  apply();
}

export function setSkin(id: string) {
  skins.current = id;
  localStorage.setItem("skin", id);
  apply();
}
