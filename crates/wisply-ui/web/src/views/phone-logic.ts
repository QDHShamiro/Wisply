export function baseOf(pathname: string): string {
  return pathname.slice(0, Math.max(0, pathname.lastIndexOf("/")));
}

export function keyOf(base: string): string {
  return `wisply.phone.token${base}`;
}

export type Input =
  | { kind: "move"; x: number; y: number }
  | { kind: "nudge"; dx: number; dy: number }
  | { kind: "click"; button?: "right"; count?: number }
  | { kind: "down" }
  | { kind: "up" }
  | { kind: "wheel"; delta: number }
  | { kind: "type"; text: string }
  | { kind: "key"; combo: string };

const NUDGE_MAX = 4000;
const WHEEL_MAX = 2400;
const clamp = (n: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, n));

/// While one input is on its way, the moves behind it become one, so the pointer never trails behind the finger.
export function queue(waiting: Input[], next: Input): Input[] {
  const last = waiting.at(-1);
  const head = waiting.slice(0, -1);
  if (last?.kind === "move" && next.kind === "move") return [...head, next];
  if (last?.kind === "nudge" && next.kind === "nudge")
    return [...head, { kind: "nudge", dx: clamp(last.dx + next.dx, -NUDGE_MAX, NUDGE_MAX), dy: clamp(last.dy + next.dy, -NUDGE_MAX, NUDGE_MAX) }];
  if (last?.kind === "wheel" && next.kind === "wheel") return [...head, { kind: "wheel", delta: clamp(last.delta + next.delta, -WHEEL_MAX, WHEEL_MAX) }];
  return [...waiting, next];
}

export type View = { zoom: number; x: number; y: number };
export type Size = { w: number; h: number };
export type Point = { x: number; y: number };

export const ZOOM_MAX = 4;

/// The picture never leaves its frame: x and y are how far it is moved to the left and up, in pixels of the page.
export function settle(v: View, frame: Size): View {
  const zoom = clamp(v.zoom, 1, ZOOM_MAX);
  return { zoom, x: clamp(v.x, 0, frame.w * (zoom - 1)), y: clamp(v.y, 0, frame.h * (zoom - 1)) };
}

/// Zooms so that the spot between the fingers stays under them.
export function zoomAt(v: View, frame: Size, at: Point, zoom: number): View {
  const to = clamp(zoom, 1, ZOOM_MAX);
  const k = to / v.zoom;
  return settle({ zoom: to, x: (v.x + at.x) * k - at.x, y: (v.y + at.y) * k - at.y }, frame);
}

/// A touched spot as a part of the PC's screen, 0 to 1.
export function spot(v: View, frame: Size, at: Point): Point {
  return { x: clamp((v.x + at.x) / (frame.w * v.zoom), 0, 1), y: clamp((v.y + at.y) / (frame.h * v.zoom), 0, 1) };
}

/// Slow fingers move the pointer exactly, fast ones far.
export function speed(d: number): number {
  return Math.round(d * (1 + Math.min(3, Math.abs(d) / 12)));
}

/// The width to ask for: sharp when zoomed in, small when not.
export function widthFor(frame: number, zoom: number, dots: number): number {
  return clamp(Math.ceil((frame * zoom * Math.min(2, dots)) / 320) * 320, 640, 2560);
}

const KINDS: Record<string, [string, string]> = {
  jpg: ["image", "image/jpeg"], jpeg: ["image", "image/jpeg"], png: ["image", "image/png"], gif: ["image", "image/gif"], webp: ["image", "image/webp"], avif: ["image", "image/avif"], bmp: ["image", "image/bmp"], svg: ["image", "image/svg+xml"],
  mp4: ["video", "video/mp4"], m4v: ["video", "video/mp4"], mov: ["video", "video/quicktime"], webm: ["video", "video/webm"],
  mp3: ["audio", "audio/mpeg"], m4a: ["audio", "audio/mp4"], wav: ["audio", "audio/wav"], ogg: ["audio", "audio/ogg"], opus: ["audio", "audio/ogg"], flac: ["audio", "audio/flac"], aac: ["audio", "audio/aac"],
};
const TEXTS = new Set("txt md log csv json jsonl yml yaml toml ini cfg conf properties xml html htm css js mjs ts tsx jsx rs java kt py rb go c h cpp hpp cs sh ps1 bat cmd sql gradle lock diff patch srt vtt tex".split(" "));

export type Look = { kind: "image" | "video" | "audio" | "text" | "none"; mime: string };

/// How a file is shown. Text stays text: a page or a script from the PC is never run here.
export function lookOf(name: string): Look {
  const ext = name.includes(".") ? name.split(".").pop()!.toLowerCase() : "";
  const known = KINDS[ext];
  if (known) return { kind: known[0] as Look["kind"], mime: known[1] };
  return TEXTS.has(ext) ? { kind: "text", mime: "text/plain" } : { kind: "none", mime: "application/octet-stream" };
}

export function size(bytes: number): string {
  if (bytes < 1000) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let n = bytes / 1024;
  let i = 0;
  while (n >= 999.5 && i < units.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n < 9.95 ? n.toFixed(1) : Math.round(n)} ${units[i]}`;
}

/// The ending the PC's speech model knows, from what the browser recorded or the phone picked.
export function soundKind(mime: string, name = ""): string {
  const ext = name.split(".").pop()!.toLowerCase();
  if (["webm", "ogg", "mp4", "m4a", "mp3", "aac", "wav", "3gp"].includes(ext)) return ext;
  const sub = mime.split(";")[0].split("/")[1] ?? "";
  const same: Record<string, string> = { mpeg: "mp3", "x-m4a": "m4a", "3gpp": "3gp", "x-wav": "wav", wave: "wav", webm: "webm", ogg: "ogg", mp4: "mp4", aac: "aac" };
  return same[sub] ?? "";
}

/// Adds spoken words to what stands in a field already.
export function joined(before: string, said: string): string {
  const head = before.trimEnd();
  return head ? `${head} ${said}` : said;
}

/// Where the next part starts after the PC said how much it has. A repeat that brings nothing on is a failure.
export function nextOffset(status: number, data: { at?: number } | null, sent: number, tries: number): { at: number; tries: number } | null {
  if (status === 200) return { at: data?.at ?? sent, tries: 0 };
  const again = status === 409 && typeof data?.at === "number" ? data.at : sent;
  const passing = status === 0 || status === 409 || status === 429 || status === 502 || status === 503;
  return passing && tries < 5 ? { at: again, tries: tries + 1 } : null;
}

/// What the address asks for: a code to pair with, a session, or one of the tabs.
export function startOf(hash: string): { code: string; session: string; tab: string } {
  const at = hash.replace(/^#/, "");
  const [, page, id = ""] = at.split("/");
  if (page === "agents") return { code: "", session: id, tab: "agents" };
  const asked = new URLSearchParams(at);
  const code = asked.get("pair") ?? "";
  const session = code ? (asked.get("s") ?? "") : "";
  return { code, session: /^[\w-]+$/.test(session) ? session : "", tab: code ? "agents" : at };
}
