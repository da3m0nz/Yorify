// Light, dark, or follow the system.

export type ThemePref = "system" | "light" | "dark";

const media = window.matchMedia("(prefers-color-scheme: dark)");

export const theme = $state<{ pref: ThemePref; dark: boolean }>({
  pref: (localStorage.getItem("theme") as ThemePref) || "system",
  dark: media.matches,
});

function apply() {
  theme.dark = theme.pref === "dark" || (theme.pref === "system" && media.matches);
  document.documentElement.dataset.theme = theme.dark ? "dark" : "light";
}

export function setTheme(pref: ThemePref) {
  theme.pref = pref;
  localStorage.setItem("theme", pref);
  apply();
}

media.addEventListener("change", apply);
apply();
