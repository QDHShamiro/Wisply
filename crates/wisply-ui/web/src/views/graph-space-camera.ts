import { pose, type Pose } from "./graph-space-layout";

const FOV = 45;
const HOME_DIST = 66;
const NARROW = 720;
const NARROW_DIST = 99;
const NEAR = 14;
const FAR = 160;
const FOCUS_DIST = 34;
const LIFT = 0.215;
const LIFT_MAX = 1.5;
const SPIN = 0.0367;
const TURN = 0.6;
const DAMP = 0.06;
const FRAMES = 60;
const WHEEL = 0.000513;
const FLY_S = 1.4;

type Flight = { t: number; from: number[]; to: number[] };

const ease = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(2 - 2 * t, 3) / 2);

/** The website's camera: drag turns with a little coasting, the wheel zooms, a chosen star is flown to. */
export function orbit(width: () => number, height: () => number) {
  const home = () => (width() && width() < NARROW ? NARROW_DIST : HOME_DIST);
  let azimuth = 0;
  let lift = LIFT;
  let dist = HOME_DIST;
  let target = [0, 0, 0];
  let coast = [0, 0];
  let flight: Flight | null = null;
  let free = true;
  const move = (share: number) => {
    azimuth += coast[0] * share;
    lift = Math.min(LIFT_MAX, Math.max(-LIFT_MAX, lift + coast[1] * share));
    coast = coast.map((v) => v * (1 - share));
  };
  const advance = (seconds: number) => {
    if (!flight) return;
    flight.t = Math.min(1, flight.t + seconds / FLY_S);
    const k = ease(flight.t);
    const [x, y, z, d] = flight.from.map((v, i) => v + ((flight as Flight).to[i] - v) * k);
    target = [x, y, z];
    dist = d;
    if (flight.t >= 1) flight = null;
  };
  return {
    pose: (aspect: number): Pose => pose(azimuth, lift, dist, target, FOV, aspect),
    turn: (dx: number, dy: number) => {
      const rate = (Math.PI * 2 * TURN) / (height() || 1);
      coast = [coast[0] - dx * rate, coast[1] + dy * rate];
    },
    zoom: (delta: number) => {
      free = false;
      flight = null;
      dist = Math.min(FAR, Math.max(NEAR, dist * Math.exp(delta * WHEEL)));
    },
    fly: (to: number[] | null) => {
      free = to === null;
      flight = { t: 0, from: [...target, dist], to: to ? [...to, FOCUS_DIST] : [0, 0, 0, home()] };
    },
    fit: () => {
      if (free && !flight) dist = home();
    },
    step: (dt: number, spin: boolean) => {
      if (spin) azimuth -= SPIN * dt;
      move(1 - Math.pow(1 - DAMP, dt * FRAMES));
      advance(dt);
    },
    /** Without animation: be there at once. */
    jump: () => {
      move(1);
      advance(FLY_S);
    },
  };
}
