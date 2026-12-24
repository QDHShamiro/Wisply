import { rgba } from "./graph-style";

export const LOOKS = ["hole", "galaxy", "plain"] as const;
export type Look = (typeof LOOKS)[number];
export type Design = { name: string; look: Look; colors: string[]; accent: string; background: string; size: number; glow: number; motion: number; dust: number; own: boolean };
export type Looks = { active: string; designs: Design[]; problem: string };

const made = (name: string, look: Look): Design => ({ name, look, colors: [], accent: "", background: "", size: 1, glow: 1, motion: 1, dust: 1, own: false });

/** What there is while an older Wisply answers, which knows no designs. */
export const BASIC: Looks = { active: "", designs: [made("Black hole", "hole"), made("Galaxy", "galaxy"), made("Plain", "plain")], problem: "" };

/** From the most work for the graphics card to the least. */
export const order = (look: Look): number => LOOKS.indexOf(look);

/** The chosen design; without a choice the look that fits the theme. */
export function active(looks: Looks, light: boolean): Design {
  const fits = light ? "plain" : "hole";
  return looks.designs.find((d) => d.name === looks.active) ?? looks.designs.find((d) => d.look === fits) ?? BASIC.designs[0];
}

export function dark(color: string): boolean {
  const [r, g, b] = rgba(color);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 0.45;
}

/** The colours of a design for the space around the dots. */
export function paint(d: Design): string {
  const out = d.background ? [`--g-sky:${d.background}`] : [];
  if (d.accent) {
    const [r, g, b] = rgba(d.accent).map((v) => Math.round(v * 255));
    const soft = { ring: 0.6, "nebula-a": 0.3, "nebula-b": 0.15, "nebula-c": 0.13 };
    for (const [name, alpha] of Object.entries(soft)) out.push(`--g-${name}:rgba(${r}, ${g}, ${b}, ${alpha})`);
  }
  return out.join(";");
}

/** A free name for the user's copy of a built-in design. */
export function copyName(looks: Looks, name: string): string {
  const taken = new Set(looks.designs.map((d) => d.name.toLowerCase()));
  for (let i = 1; ; i++) {
    const next = i === 1 ? name : `${name} ${i}`;
    if (!taken.has(next.toLowerCase())) return next;
  }
}
