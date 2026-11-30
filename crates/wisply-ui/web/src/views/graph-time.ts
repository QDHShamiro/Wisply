export const HOUR = 3600;

export function steps(t0: number, t1: number): number {
  return Math.max(1, Math.ceil((t1 - t0) / HOUR));
}

export function upTo(t0: number, t1: number, step: number): number {
  const first = Math.floor(t0 / HOUR) * HOUR;
  return step >= steps(t0, t1) ? t1 : Math.min(t1, first + Math.max(1, step) * HOUR);
}

export function stamp(until: number, zone?: string): string {
  const when = new Date(until * 1000);
  const day = when.toLocaleDateString("en-US", { year: "numeric", month: "short", day: "numeric", timeZone: zone });
  const time = when.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", timeZone: zone });
  return `${day}, ${time}`;
}
