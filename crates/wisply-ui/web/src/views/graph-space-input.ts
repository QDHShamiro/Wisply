import { frame } from "./graph-pace";

const SLOP = 4;

export type Hands = {
  hover: (e: MouseEvent | null) => void;
  turn: (dx: number, dy: number) => void;
  zoom: (delta: number) => void;
  click: (e: MouseEvent) => void;
  open: (e: MouseEvent) => void;
};

/** Mouse and touch on the star canvas: a drag turns, a click without drag picks. */
export function input(canvas: HTMLCanvasElement, hands: Hands): { held: () => boolean; stop: () => void } {
  let from: { x: number; y: number; dragged: boolean } | null = null;
  let looking: PointerEvent | null = null;
  let dead = false;
  const look = frame(() => {
    if (!dead && looking) hands.hover(looking);
  });
  const on: [string, (e: never) => void][] = [
    [
      "pointerdown",
      (e: PointerEvent) => {
        if (e.button !== 0) return;
        from = { x: e.clientX, y: e.clientY, dragged: false };
        canvas.setPointerCapture(e.pointerId);
      },
    ],
    [
      "pointermove",
      (e: PointerEvent) => {
        if (!from) {
          looking = e;
          look();
          return;
        }
        const dx = e.clientX - from.x;
        const dy = e.clientY - from.y;
        if (!from.dragged && Math.hypot(dx, dy) < SLOP) return;
        from = { x: e.clientX, y: e.clientY, dragged: true };
        hands.turn(dx, dy);
      },
    ],
    [
      "pointerup",
      (e: PointerEvent) => {
        const was = from;
        from = null;
        if (was && !was.dragged) hands.click(e);
      },
    ],
    [
      "pointercancel",
      () => {
        from = null;
      },
    ],
    [
      "pointerleave",
      () => {
        looking = null;
        if (!from) hands.hover(null);
      },
    ],
    ["dblclick", (e: MouseEvent) => hands.open(e)],
  ];
  const wheel = (e: WheelEvent) => {
    e.preventDefault();
    hands.zoom(e.deltaY);
  };
  for (const [type, run] of on) canvas.addEventListener(type, run as EventListener);
  canvas.addEventListener("wheel", wheel, { passive: false });
  return {
    held: () => from !== null,
    stop: () => {
      dead = true;
      for (const [type, run] of on) canvas.removeEventListener(type, run as EventListener);
      canvas.removeEventListener("wheel", wheel);
    },
  };
}
