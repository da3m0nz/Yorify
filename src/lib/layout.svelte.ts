/** Window layout choices: where the player sits, and a sidebar of icons only. */
export type SidebarMode = "full" | "icons" | "auto";
/** Top: a bar above the page with a now-playing display in the middle.
 *  Bottom: a bar under everything. Floating: a rounded bar over the page. */
export type PlayerPlace = "top" | "bottom" | "floating";

function firstPlace(): PlayerPlace {
  const saved = localStorage.getItem("playerPlace") as PlayerPlace | null;
  if (saved) return saved;
  // Before 1.3: a floating bar or a bottom bar.
  return localStorage.getItem("floatingBar") === "1" ? "floating" : "bottom";
}

export const layout = $state({
  player: firstPlace(),
  sidebar: (localStorage.getItem("sidebarMode") as SidebarMode) || "auto",
  width: window.innerWidth,
});

window.addEventListener("resize", () => (layout.width = window.innerWidth));

/** Icons only: chosen, or automatic when the window is narrow. */
export function compact(): boolean {
  return layout.sidebar === "icons" || (layout.sidebar === "auto" && layout.width < 960);
}

export function setPlayerPlace(p: PlayerPlace) {
  layout.player = p;
  localStorage.setItem("playerPlace", p);
}

export function setSidebar(m: SidebarMode) {
  layout.sidebar = m;
  localStorage.setItem("sidebarMode", m);
}
