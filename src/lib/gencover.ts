// Generated covers for albums without artwork: colours picked from the name
// (or id), so an album always looks the same, and its first letter.

export interface GenCover {
  hue: number;
  turn: number;
  angle: number;
  letter: string;
}

export function genCover(id: number | null | undefined, title = ""): GenCover | null {
  if (id == null && !title) return null;
  let h = 2166136261;
  const key = title || String(id ?? "");
  for (let i = 0; i < key.length; i++) h = Math.imul(h ^ key.charCodeAt(i), 16777619);
  const n = h >>> 0;
  return {
    hue: n % 360,
    turn: 25 + ((n >> 9) % 50),
    angle: 120 + ((n >> 17) % 90),
    letter: [...title.replace(/^(the|a|an)\s+/i, "").trim()][0]?.toUpperCase() ?? "",
  };
}

/** The two colours of the gradient, as CSS. */
export const genColours = (g: GenCover): [string, string] => [
  `hsl(${g.hue} 55% 58%)`,
  `hsl(${(g.hue + g.turn) % 360} 50% 32%)`,
];
