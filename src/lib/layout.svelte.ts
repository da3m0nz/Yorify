/** Window layout choices: a floating player bar, and a sidebar of icons only. */
export type SidebarMode = "full" | "icons" | "auto";

export const layout = $state({
  floating: localStorage.getItem("floatingBar") === "1",
  sidebar: (localStorage.getItem("sidebarMode") as SidebarMode) || "auto",
  width: window.innerWidth,
});

window.addEventListener("resize", () => (layout.width = window.innerWidth));

/** Icons only: chosen, or automatic when the window is narrow. */
export function compact(): boolean {
  return layout.sidebar === "icons" || (layout.sidebar === "auto" && layout.width < 960);
}

export function setFloating(on: boolean) {
  layout.floating = on;
  localStorage.setItem("floatingBar", on ? "1" : "0");
}

export function setSidebar(m: SidebarMode) {
  layout.sidebar = m;
  localStorage.setItem("sidebarMode", m);
}
