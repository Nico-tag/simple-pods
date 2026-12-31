/**
 * The picture of the case and earbuds, and how it moves. To change the art, replace this folder
 * and keep `createArt`. The models are made for this app (../../models): no product images.
 */
import type { Pair, Shape } from "../state";
import { ALONE, FOOT, GAP, MIDDLE, SIZE, type Places } from "../places";
import type { Pose, Stage } from "./gl";

export interface Art {
  /** Where things stand. Called only while the picture is faded out. */
  place(at: Places): void;
  /** Which earbuds. Before `place`. */
  wear(shape: Shape): void;
  update(p: Pair | null): void;
  /** The case stands open, also with no pair to speak of: they are to be put in. */
  invite(on: boolean): void;
  /** The window is on screen: start moving. */
  start(): void;
  /** The window is gone: stand still, as before the start. */
  rest(): void;
}

export interface Motion {
  /** Full turns before it comes to rest facing front. */
  turns: number;
  /** The case is closed at first and opens in front of the user. */
  opens: boolean;
}

const TAU = Math.PI * 2;
/** One turn in 6 s, as on the iPhone. */
const SPEED = TAU / 6;
/** The case faces front at the moment the card comes to rest. */
const LEAD = 0.48 * SPEED;
const SLOWING = Math.PI / 2;
/** The camera looks slightly down into the open case. */
const TILT = (7 * Math.PI) / 180;
/** After the card started to rise. */
const OPEN_AFTER = 260;
const LOW = 20;

export async function createArt(box: HTMLElement, motion: Motion, note: (text: string) => void): Promise<Art> {
  box.setAttribute("aria-hidden", "true");
  try {
    const { createStage } = await import("./gl");
    const font = getComputedStyle(document.body).fontFamily;
    await document.fonts.load(`400 46px ${font}`, "LR");
    return moving(box, await createStage(font), motion, note);
  } catch (e) {
    // No WebGL, e.g. in a remote session or with a broken driver.
    note(`still pictures instead of 3D: ${e}`);
    return (await import("./still")).createStill(box);
  }
}

function color(name: string): [number, number, number] {
  const n = parseInt(getComputedStyle(document.documentElement).getPropertyValue(name).trim().slice(1), 16);
  return [(n >> 16) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

function moving(box: HTMLElement, stage: Stage, motion: Motion, note: (text: string) => void): Art {
  // Pictures for documents: `&turn=30` holds it there. Gone from the built app.
  const held = import.meta.env.DEV ? new URLSearchParams(location.search).get("turn") : null;
  const still = held !== null || matchMedia("(prefers-reduced-motion: reduce)").matches;
  const front = (Number(held) * Math.PI) / 180;
  const [ok, low] = [color("--art-led"), color("--art-led-low")];
  let [width, height] = [0, 0];
  const lid = { x: 0, v: 0, to: 0 };
  let at: Places | null = null;
  let pair: Pair | null = null;
  let invites = false;
  let worn: Shape = "pro";
  let angle = still ? front : -LEAD;
  let end = 0;
  let started = 0;
  let last = 0;
  let frame = 0;
  let ratio = 0;
  const pace = { drawn: 0, ms: 0, late: 0, worst: 0 };

  box.append(stage.canvas);
  stage.canvas.addEventListener("webglcontextlost", async () => {
    cancelAnimationFrame(frame);
    note("the graphics driver stopped, still pictures from here");
    const flat = (await import("./still")).createStill(box);
    if (at) flat.place(at);
    flat.update(pair);
    flat.wear(worn);
    flat.invite(invites);
    [art.place, art.update, art.wear, art.invite] = [flat.place, flat.update, flat.wear, flat.invite];
    art.start = art.rest = () => {};
  });
  /** The box has no size, or a wrong one, for as long as the window is not on screen. */
  function measure() {
    [width, height] = [box.clientWidth, box.clientHeight];
    ratio = 0;
    draw();
  }
  new ResizeObserver(measure).observe(box);
  // Also fires when the window moves to a screen with another scale.
  addEventListener("resize", measure);
  addEventListener("leave", tell);

  /** How smooth it was, once per movement. */
  function tell() {
    if (pace.drawn > 30) {
      const each = (pace.ms / pace.drawn).toFixed(1);
      note(`${pace.drawn} pictures, one every ${each} ms, ${pace.late} late, longest gap ${pace.worst.toFixed(0)} ms, ${stage.by}`);
    }
    Object.assign(pace, { drawn: 0, ms: 0, late: 0, worst: 0 });
  }

  /** A graphics driver does much of its work at the first picture of each kind, and a hidden
   *  window leaves it for later. So each kind is drawn once now, while nobody waits. */
  function warmUp() {
    for (const [lid, seen] of [[0, 1], [0.5, 0.28]] as const) {
      stage.draw({
        turn: 0.3,
        tilt: 0,
        lid,
        pair: { x: 60, y: 60, gap: GAP.together, size: SIZE / 2, left: seen, right: seen },
        case: { x: 200, y: 60, size: SIZE / 2, alpha: 1 },
        led: { color: ok, glow: 1 },
      });
    }
    stage.finish();
  }

  /** With no pair to speak of, the pictures only stand there. */
  const rests = () => at!.split || !pair;

  function draw() {
    if (!at) return;
    // Before the window shows, if its size is known: the graphics driver prepares things at the
    // first drawing, and that must not fall into the entrance.
    if (!width) [width, height] = [box.clientWidth, box.clientHeight];
    if (!width) return;
    const zoom = at.case === null ? ALONE : 1;
    if (ratio !== devicePixelRatio) stage.resize(width, height, (ratio = devicePixelRatio));
    const seen = (p: { battery: number | null } | undefined) => (pair && p?.battery === null ? 0.28 : 1);
    const pose: Pose = {
      turn: rests() ? 0 : angle,
      tilt: TILT * Math.min(1, lid.x),
      lid: lid.x,
      pair: { x: at.pair * width, y: height - FOOT, gap: (at.split ? GAP.split : GAP.together) * zoom, size: SIZE * zoom, left: seen(pair?.left), right: seen(pair?.right) },
      case: { x: (at.case ?? 0) * width, y: height - MIDDLE, size: SIZE, alpha: at.case === null ? 0 : 1 },
      led: { color: (pair?.case.battery ?? 100) <= LOW ? low : ok, glow: pair ? 1 : 0 },
    };
    stage.draw(pose);
  }

  /** Moves everything by `dt` seconds. Returns whether something is still moving. */
  function step(dt: number, now: number): boolean {
    let busy = false;
    if (!rests() && angle < end) {
      const left = end - angle;
      // Constant speed, and an even slowing down over the last quarter turn.
      angle += dt * SPEED * Math.min(1, Math.sqrt(left / SLOWING));
      if (end - angle < 0.002) angle = end;
      busy = angle < end;
    }
    const waiting = motion.opens && now < started + OPEN_AFTER;
    if (lid.x !== lid.to || lid.v !== 0) {
      busy = true;
      if (!waiting) {
        // Opening swings a little; closing snaps shut like the magnet does.
        const [damping, response] = lid.to ? [0.78, 0.62] : [1, 0.34];
        const w = TAU / response;
        for (let i = 0; i < 4; i++) {
          lid.v += (dt / 4) * (w * w * (lid.to - lid.x) - 2 * damping * w * lid.v);
          lid.x += (dt / 4) * lid.v;
        }
        if (lid.x < 0) [lid.x, lid.v] = [0, 0];
        if (Math.abs(lid.x - lid.to) < 0.001 && Math.abs(lid.v) < 0.01) [lid.x, lid.v] = [lid.to, 0];
      }
    }
    return busy;
  }

  function tick(now: number) {
    // 60 pictures a second are enough for a slow turn, also on a 120 Hz screen.
    const dt = now - last;
    if (dt < 12) {
      frame = requestAnimationFrame(tick);
      return;
    }
    last = now;
    pace.drawn++;
    pace.ms += dt;
    if (dt > 25) pace.late++;
    pace.worst = Math.max(pace.worst, dt);
    const busy = step(Math.min(dt, 50) / 1000, now);
    draw();
    frame = busy ? requestAnimationFrame(tick) : 0;
    if (!busy) tell();
  }

  function wake() {
    if (!started) return draw();
    if (still) {
      [lid.x, lid.v] = [lid.to, 0];
      return draw();
    }
    if (frame) return;
    last = performance.now() - 16;
    frame = requestAnimationFrame(tick);
  }

  const art: Art = {
    wear(shape) {
      if (shape === worn) return;
      worn = shape;
      stage.wear(shape).then(
        () => {
          if (!frame) warmUp();
          draw();
        },
        (e) => note(`the pictures of "${shape}" did not come: ${e}`),
      );
    },
    place(to) {
      at = to;
      // A new arrangement starts from the front again.
      if (started && !still) [angle, end] = [0, motion.turns * TAU];
      wake();
    },
    update(p) {
      pair = p;
      if (invites || p?.lid === "open") lid.to = 1;
      else if (p?.lid === "closed" || !p) lid.to = 0;
      if (!started && !motion.opens) lid.x = lid.to;
      wake();
    },
    invite(on) {
      if (on === invites) return;
      invites = on;
      art.update(pair);
    },
    start() {
      if (started) return;
      started = performance.now();
      if (!still) end = motion.turns * TAU;
      wake();
    },
    rest() {
      cancelAnimationFrame(frame);
      [started, frame, end] = [0, 0, 0];
      angle = still ? front : -LEAD;
      [lid.x, lid.v] = [motion.opens ? 0 : lid.to, 0];
      draw();
    },
  };
  stage.resize(300, 150, 1);
  warmUp();
  return art;
}
