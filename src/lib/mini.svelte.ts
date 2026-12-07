// Mini player choices shared by the main window (Settings) and the mini player.
export type MiniFade = "off" | "controls" | "player";

export const miniPrefs = $state<{ fade: MiniFade }>({
  fade: (localStorage.getItem("miniFade") as MiniFade) || "controls",
});

export function setMiniFade(f: MiniFade) {
  miniPrefs.fade = f;
  localStorage.setItem("miniFade", f);
}

window.addEventListener("storage", (e) => {
  if (e.key === "miniFade" && e.newValue) miniPrefs.fade = e.newValue as MiniFade;
});
