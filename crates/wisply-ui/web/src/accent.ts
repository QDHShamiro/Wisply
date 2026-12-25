const KEY = "wisply.accent";
export const HEX = /^#[0-9a-f]{6}$/i;
const STEP = 0.02;
const READABLE = 4.5;
const EDGE = 0.95;
const INKS = ["#0a0f22", "#ffffff"] as const;
const NAMES = ["--accent", "--accent-soft", "--on-accent", "--g-edge-on"] as const;

type Rgb = [number, number, number];
type Ground = { surfaces: string[]; tint: number; towards: string };
const GROUNDS = {
  dark: { surfaces: ["#0f1015", "#0b0c10", "#171920", "#1f222c"], tint: 0.14, towards: "#ffffff" },
  light: { surfaces: ["#f5f6fa", "#e7eaf2", "#ffffff", "#e9ecf4"], tint: 0.13, towards: "#000000" },
  glass: { surfaces: ["#0a0b12", "#2c2e38"], tint: 0.2, towards: "#ffffff" },
} satisfies Record<string, Ground>;
export type Theme = keyof typeof GROUNDS;

export const PRESETS = [
  { id: "blue", hex: "#5b8cff" },
  { id: "sky", hex: "#38bdf8" },
  { id: "teal", hex: "#2dd4bf" },
  { id: "green", hex: "#4ade80" },
  { id: "gold", hex: "#fbbf24" },
  { id: "pink", hex: "#f472b6" },
  { id: "violet", hex: "#a78bfa" },
] as const;

const rgb = (hex: string): Rgb => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)) as Rgb;
const mix = (a: Rgb, b: Rgb, part: number): Rgb => a.map((v, i) => v + (b[i] - v) * part) as Rgb;
const toHex = (c: Rgb): string => `#${c.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("")}`;
const shine = (c: Rgb): number => {
  const [r, g, b] = c.map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: Rgb, b: Rgb): number => {
  const [low, high] = [shine(a), shine(b)].sort((x, y) => x - y);
  return (high + 0.05) / (low + 0.05);
};

function readable(c: Rgb, { surfaces, tint }: Ground): boolean {
  return surfaces.map(rgb).every((s) => contrast(c, s) >= READABLE && contrast(c, mix(s, c, tint)) >= READABLE);
}

/** The nearest shade of `hex` that stays readable as text in this theme. */
export function fit(hex: string, theme: Theme): string {
  const ground = GROUNDS[theme];
  let out = hex.toLowerCase();
  for (let part = STEP; part < 1 && !readable(rgb(out), ground); part += STEP) out = toHex(mix(rgb(hex), rgb(ground.towards), part));
  return out;
}

export function ink(hex: string): string {
  const [dark, light] = INKS;
  return contrast(rgb(hex), rgb(dark)) >= contrast(rgb(hex), rgb(light)) ? dark : light;
}

/** The chosen colour, or null for Wisply blue. */
export function load(): string | null {
  const saved = localStorage.getItem(KEY);
  return saved && HEX.test(saved) ? saved.toLowerCase() : null;
}

export function choose(hex: string | null): void {
  if (hex === null || hex.toLowerCase() === PRESETS[0].hex) localStorage.removeItem(KEY);
  else if (HEX.test(hex)) localStorage.setItem(KEY, hex.toLowerCase());
  apply();
}

export function apply(): void {
  const { dataset, style } = document.documentElement;
  const chosen = load();
  if (chosen) {
    const theme = (dataset.theme ?? "dark") as Theme;
    const color = fit(chosen, theme);
    const rgba = (alpha: number) => `rgba(${rgb(color).join(", ")}, ${alpha})`;
    const values = [color, rgba(GROUNDS[theme].tint), ink(color), rgba(EDGE)];
    NAMES.forEach((name, i) => style.setProperty(name, values[i]));
  } else for (const name of NAMES) style.removeProperty(name);
  window.dispatchEvent(new Event("accent"));
}
