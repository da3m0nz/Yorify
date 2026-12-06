// Light, dark, follow the system, or Glass: dark, with see-through panels over
// the blurred artwork of the song that is playing.

export type ThemePref = "system" | "light" | "dark" | "glass";

const media = window.matchMedia("(prefers-color-scheme: dark)");

export const theme = $state<{ pref: ThemePref; dark: boolean }>({
  pref: (localStorage.getItem("theme") as ThemePref) || "system",
  dark: media.matches,
});

function apply() {
  theme.dark = theme.pref === "dark" || theme.pref === "glass" || (theme.pref === "system" && media.matches);
  document.documentElement.dataset.theme = theme.dark ? "dark" : "light";
  if (theme.pref === "glass") document.documentElement.dataset.glass = "";
  else delete document.documentElement.dataset.glass;
}

export function setTheme(pref: ThemePref) {
  theme.pref = pref;
  localStorage.setItem("theme", pref);
  apply();
}

media.addEventListener("change", apply);
apply();
