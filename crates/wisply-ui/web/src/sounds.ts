/** How a tone rings: parts of it as [times the pitch, how loud, how long]. */
type Voice = { parts: [number, number, number][]; len: number; rise?: number; from?: number };
/** Notes as [pitch in Hz, start in seconds]. */
type Sound = Voice & { notes: [number, number][] };

export const SOUNDS = {
  glass: { notes: [[1318.5, 0], [1975.5, 0.09]], parts: [[1, 0.7, 1], [2.76, 0.18, 0.5], [5.4, 0.05, 0.25]], len: 0.75 },
  chime: { notes: [[784, 0], [1046.5, 0.1], [1318.5, 0.2]], parts: [[1, 0.8, 1], [2, 0.14, 0.6], [3, 0.04, 0.4]], len: 0.85 },
  marimba: { notes: [[523.25, 0], [784, 0.12]], parts: [[1, 1, 1], [3.93, 0.2, 0.25], [9.2, 0.04, 0.12]], len: 0.4 },
  drop: { notes: [[1050, 0], [1400, 0.12]], parts: [[1, 0.9, 1]], len: 0.18, from: 0.45 },
  bell: { notes: [[880, 0]], parts: [[0.5, 0.25, 1], [1, 0.7, 0.9], [2, 0.25, 0.6], [2.74, 0.14, 0.45], [5.2, 0.04, 0.2]], len: 1.7 },
  harp: { notes: [[523.25, 0], [659.25, 0.06], [784, 0.12], [1046.5, 0.18]], parts: [[1, 0.6, 1], [2, 0.2, 0.7], [3, 0.08, 0.5], [4, 0.03, 0.3]], len: 0.6 },
  soft: { notes: [[440, 0], [554.4, 0.05], [659.25, 0.1]], parts: [[1, 0.5, 1], [2, 0.06, 0.7]], len: 0.9, rise: 0.07 },
} satisfies Record<string, Sound>;
export type SoundName = keyof typeof SOUNDS;

const RISE_S = 0.004;
const QUIET = 0.0001;
const ROOM_S = 0.8;
const ROOM = 0.16;
const LEVEL = 0.4;

/** A small room, so that the tones do not end dry. */
function room(ctx: BaseAudioContext): ConvolverNode {
  const buffer = ctx.createBuffer(2, ctx.sampleRate * ROOM_S, ctx.sampleRate);
  for (const side of [0, 1]) {
    const data = buffer.getChannelData(side);
    for (let i = 0; i < data.length; i++) data[i] = (Math.random() * 2 - 1) * (1 - i / data.length) ** 4;
  }
  return new ConvolverNode(ctx, { buffer });
}

/** Puts a sound into `ctx`, `loud` from 0 to 1. */
export function ring(ctx: BaseAudioContext, name: SoundName, loud: number): void {
  const s: Sound = SOUNDS[name];
  const out = new GainNode(ctx, { gain: LEVEL * loud });
  const wet = new GainNode(ctx, { gain: ROOM });
  out.connect(ctx.destination);
  out.connect(room(ctx)).connect(wet).connect(ctx.destination);
  for (const [pitch, at] of s.notes)
    for (const [times, gain, long] of s.parts) {
      const from = ctx.currentTime + 0.02 + at;
      const rise = s.rise ?? RISE_S;
      const end = from + rise + s.len * long;
      const tone = new OscillatorNode(ctx, { frequency: pitch * times });
      if (s.from) {
        tone.frequency.setValueAtTime(pitch * times * s.from, from);
        tone.frequency.exponentialRampToValueAtTime(pitch * times, from + s.len / 2);
      }
      const level = new GainNode(ctx, { gain: 0 });
      level.gain.setValueAtTime(QUIET, from);
      level.gain.exponentialRampToValueAtTime(gain, from + rise);
      level.gain.exponentialRampToValueAtTime(QUIET, end);
      tone.connect(level).connect(out);
      tone.start(from);
      tone.stop(end);
    }
}

let ctx: AudioContext | null = null;
export async function play(name: SoundName, percent: number): Promise<void> {
  ctx ??= new AudioContext();
  if (ctx.state !== "running") await ctx.resume();
  ring(ctx, name, percent / 100);
}
