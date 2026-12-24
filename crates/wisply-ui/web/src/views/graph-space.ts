import type { Attrs, Net } from "./graph-data";
import type { Design } from "./graph-design";
import { gaming } from "./graph-motion";
import { frame } from "./graph-pace";
import { orbit } from "./graph-space-camera";
import { input } from "./graph-space-input";
import { names, type Area } from "./graph-space-names";
import { scene } from "./graph-space-scene";
import { web } from "./graph-space-web";

const AREAS = 6;
const DPR_MAX = 1.5;
const STEP_MAX = 0.05;

export type Space = {
  sift: (shown: (a: Attrs) => boolean) => boolean;
  counts: () => [number, number];
  light: (focus: string | null, hover: string | null) => void;
  center: (node: string | null) => void;
  stop: () => void;
};

export type Group = { key: string; name: string; count: number; hub: string };
export type Touch = { hover: (n: string | null) => void; click: (n: string | null) => void; open: (n: string) => void; lost: () => void };

/** Runs `step` every frame while the window is visible, motion is wanted and no game runs. */
function loop(step: (dt: number) => void, once: () => void, motion: number) {
  const still = motion === 0 || window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  let raf = 0;
  let last = 0;
  let game = true;
  let dead = false;
  const tick = (now: number) => {
    raf = requestAnimationFrame(tick);
    const dt = Math.min(STEP_MAX, (now - last) / 1000);
    last = now;
    step(dt);
  };
  const sync = () => {
    if (!dead && !document.hidden && !game && !still) {
      if (raf) return;
      last = performance.now();
      raf = requestAnimationFrame(tick);
      return;
    }
    cancelAnimationFrame(raf);
    raf = 0;
  };
  const queue = frame(() => {
    if (!dead && !raf) once();
  });
  document.addEventListener("visibilitychange", sync);
  const quit = gaming((on) => {
    game = on;
    sync();
    queue();
  });
  return {
    running: () => raf !== 0,
    queue,
    stop: () => {
      dead = true;
      sync();
      quit();
      document.removeEventListener("visibilitychange", sync);
    },
  };
}

/** The graph as stars around a black hole: drag turns it, the wheel zooms. Null without a real GPU. */
export function space(stars: HTMLCanvasElement, labels: HTMLElement, g: Net, home: Map<string, string>, groups: Group[], design: Design, touch: Touch): Space | null {
  const sky = scene(stars, design);
  if (!sky) return null;
  const net = web(g, home, design.colors.length > 0);
  const cam = orbit(
    () => stars.clientWidth,
    () => stars.clientHeight,
  );
  const areas: Area[] = groups.slice(0, AREAS).map((a) => ({ name: a.name, count: a.count, hub: a.hub, at: net.middle(a.key) }));
  const tags = names(labels, net.at, net.label, areas, (hub) => touch.click(hub));
  let seconds = 0;
  let camera = cam.pose(1);
  let dead = false;

  const paint = () => {
    const wide = stars.clientWidth;
    const tall = stars.clientHeight;
    if (!wide || !tall) return;
    const dpr = Math.min(window.devicePixelRatio || 1, DPR_MAX);
    camera = cam.pose(wide / tall);
    sky.draw(camera, seconds, Math.round(wide * dpr), Math.round(tall * dpr), net.dimmed());
    tags(camera, wide, tall, ...net.wanted());
  };
  const run = loop((dt) => {
    seconds += dt * design.motion;
    cam.step(dt, !hands.held() && net.hovered() === null ? design.motion : 0);
    paint();
  }, paint, design.motion);
  const redraw = () => {
    if (run.running()) return;
    cam.jump();
    run.queue();
  };

  const under = (e: MouseEvent) => {
    const box = stars.getBoundingClientRect();
    return net.under(camera, e.clientX - box.left, e.clientY - box.top, box.width, box.height);
  };
  const hands = input(stars, {
    hover: (e) => {
      const i = e ? under(e) : null;
      if (i === net.hovered()) return;
      stars.style.cursor = i === null ? "" : "pointer";
      touch.hover(i === null ? null : net.keys[i]);
    },
    turn: (dx, dy) => {
      cam.turn(dx, dy);
      redraw();
    },
    zoom: (delta) => {
      cam.zoom(delta);
      redraw();
    },
    click: (e) => {
      const i = under(e);
      if (i === null && net.focused() === null) return;
      touch.click(i === null || i === net.focused() ? null : net.keys[i]);
    },
    open: (e) => {
      const i = under(e);
      if (i !== null) touch.open(net.keys[i]);
    },
  });

  const wire = () => {
    sky.links(net.links());
    sky.stars(net.stars());
    sky.lit(net.lit());
  };
  const lost = () => {
    stop();
    touch.lost();
  };
  stars.addEventListener("webglcontextlost", lost);
  const sized = new ResizeObserver(() => {
    cam.fit();
    redraw();
  });
  sized.observe(stars);

  function stop(): void {
    if (dead) return;
    dead = true;
    run.stop();
    hands.stop();
    sized.disconnect();
    stars.removeEventListener("webglcontextlost", lost);
    sky?.stop();
  }

  wire();

  return {
    sift: (shown) => {
      if (!net.sift(shown)) return false;
      wire();
      run.queue();
      return true;
    },
    counts: net.shown,
    light: (focus, hover) => {
      net.light(focus, hover);
      sky.stars(net.stars());
      sky.lit(net.lit());
      run.queue();
    },
    center: (node) => {
      const i = net.find(node);
      cam.fly(i === null ? null : [net.at[i * 3], net.at[i * 3 + 1], net.at[i * 3 + 2]]);
      redraw();
    },
    stop,
  };
}
