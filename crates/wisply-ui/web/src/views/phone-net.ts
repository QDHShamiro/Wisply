import type { Done } from "../api";
import { T } from "../text";
import { BASE, TOKEN_KEY, type Wire, http } from "./agent-data";
import { nextOffset } from "./phone-logic";

const PART = 2 * 1024 * 1024;
const RETRY_MS = 1500;
export const FILE_MAX = 1024 * 1024 * 1024;

const auth = () => ({ Authorization: `Bearer ${localStorage.getItem(TOKEN_KEY) ?? ""}` });
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function get<R>(path: string): Promise<R | null> {
  const r = await http("GET", path);
  return r.ok ? (r.data as R) : null;
}

export const post = (path: string, body: unknown): Promise<Wire> => http("POST", path, body);

const TRIES = 4;

/// A command of the window, run on the PC.
export async function live(argv: string[], body?: string): Promise<Done> {
  for (let n = 1; ; n++) {
    const r = await http("POST", "/v1/live", { argv, body });
    if (r.ok) return r.data as Done;
    // Refused before it ran, so asking again does nothing twice.
    if (r.status === 429 && n < TRIES) await wait(RETRY_MS * n);
    else return { code: 1, out: `err: ${r.status === 0 ? T.phone.offline : r.status === 413 ? T.phone.files.large : T.phone.failed}` };
  }
}

const ALONG_MAX = 5 * 1024 * 1024;

export async function keep(file: File): Promise<string> {
  if (file.size <= ALONG_MAX) return "";
  const got = await upload(file, "", () => {}, new AbortController().signal);
  if (!got.path) throw new Error(got.error ?? T.phone.failed);
  return got.path;
}

async function raw(path: string, body: Blob, signal?: AbortSignal): Promise<Wire> {
  try {
    const res = await fetch(BASE + path, { method: "POST", headers: { ...auth(), "Content-Type": "application/octet-stream" }, body, signal });
    const text = await res.text();
    return { ok: res.ok, status: res.status, data: text ? JSON.parse(text) : null };
  } catch {
    return { ok: false, status: 0, data: null };
  }
}

export async function speech(sound: Blob, kind: string, lang: string): Promise<{ text?: string; error?: string }> {
  const r = await raw(`/v1/speech?type=${kind}${lang ? `&lang=${lang}` : ""}`, sound);
  return r.ok ? (r.data as { text?: string; error?: string }) : { error: r.status === 0 ? T.phone.offline : T.phone.failed };
}

/// Sends a file in parts. After a gap in the connection it goes on where the PC stopped. Gives the path on the PC.
export async function upload(file: File, dir: string, onPart: (pct: number) => void, signal: AbortSignal): Promise<{ path?: string; error?: string }> {
  if (file.size > FILE_MAX) return { error: T.phone.files.large };
  const id = [...crypto.getRandomValues(new Uint8Array(12))].map((b) => b.toString(16).padStart(2, "0")).join("");
  const query = `id=${id}&name=${encodeURIComponent(file.name)}${dir ? `&dir=${encodeURIComponent(dir)}` : ""}`;
  let [at, tries] = [0, 0];
  for (;;) {
    const end = Math.min(file.size, at + PART);
    onPart(file.size ? Math.floor((at / file.size) * 100) : 0);
    const r = await raw(`/v1/files?${query}&offset=${at}${end === file.size ? "&end=1" : ""}`, file.slice(at, end), signal);
    if (signal.aborted) return {};
    const data = r.data as { at?: number; path?: string } | null;
    if (r.ok && data?.path) return { path: data.path };
    const next = nextOffset(r.status, data, at, tries);
    if (!next) return { error: r.status === 507 ? T.phone.files.full : r.status === 0 ? T.phone.offline : T.phone.failed };
    if (next.tries) await wait(RETRY_MS * next.tries);
    ({ at, tries } = next);
  }
}

/// Loads a file in parts, at most `max` bytes of it.
export async function load(path: string, mime: string, max: number, onPart: (pct: number) => void, signal: AbortSignal): Promise<{ blob?: Blob; size: number }> {
  const parts: Blob[] = [];
  let [at, size, tries] = [0, 1, 0];
  while (at < Math.min(size, max)) {
    try {
      const res = await fetch(`${BASE}/v1/file?path=${encodeURIComponent(path)}&from=${at}&max=${Math.min(PART, max - at)}`, { headers: auth(), signal });
      if (!res.ok) return { size: 0 };
      size = Number(res.headers.get("X-Size") ?? 0);
      const part = await res.blob();
      if (!part.size) break;
      parts.push(part);
      at += part.size;
      tries = 0;
      onPart(Math.floor((at / Math.max(1, Math.min(size, max))) * 100));
    } catch {
      if (signal.aborted || ++tries > 5) return { size: 0 };
      await wait(RETRY_MS * tries);
    }
  }
  return { blob: new Blob(parts, { type: mime }), size };
}
