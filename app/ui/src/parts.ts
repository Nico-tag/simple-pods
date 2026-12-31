/** Pieces both windows use. Each builds its elements once and returns how to update them. */
import { createArt, type Motion } from "./art";
import { drawing } from "./art/pieces";
import { calm } from "./calm";
import { h, icons, say, svg } from "./dom";
import { places, type Places } from "./places";
import type { Bridge, Kind, Pair, State } from "./state";
import { action, status, title, type Action, unpaired } from "./words";

const LOW = 20;

export interface Part {
  el: HTMLElement;
  update(s: State): void;
}

/** The name in the middle, what is going on under it, and one round button in the corner. */
export function heading(button: HTMLElement): Part {
  const name = h("h1", { id: "title" });
  const line = h("p", { class: "status", role: "status" });
  const fit = () => {
    // A long name gets smaller letters first, and only then an ellipsis.
    name.style.fontSize = "";
    const room = name.clientWidth / name.scrollWidth;
    if (room < 1) name.style.fontSize = `${Math.max(17, parseFloat(getComputedStyle(name).fontSize) * room - 0.5)}px`;
  };
  void document.fonts.ready.then(fit);
  return {
    el: h("header", {}, name, line, button),
    update(s) {
      const t = title(s);
      if (name.textContent !== t) {
        say(name, t);
        name.title = t;
        fit();
      }
      say(line, status(s), true);
    },
  };
}

type Who = "pair" | "left" | "right" | "case" | "all";
const spoken: Record<Who, string> = { all: "Battery", pair: "Left and right", left: "Left", right: "Right", case: "Case" };

function level() {
  const ring = svg(`<svg viewBox="0 0 36 36" class="ring"><circle cx="18" cy="18" r="16.35"/><circle class="part" cx="18" cy="18" r="16.35" pathLength="100"/></svg>`);
  const part = ring.querySelector<SVGElement>(".part")!;
  const inside = h("div", { class: "dial" }, ring, icons.bolt());
  const label = h("dt");
  const badge = h("span", { class: "badge", "aria-hidden": "true" });
  const value = h("span");
  const charging = h("span", { class: "spoken" });
  const el = h("div", { class: "level" }, label, h("dd", {}, inside, badge, value, charging));
  return {
    el,
    place(who: Who, x: number, marked: boolean) {
      el.style.left = `${x * 100}%`;
      say(label, spoken[who]);
      badge.classList.toggle("round-mark", who !== "case");
      badge.replaceChildren(...(!marked ? [] : who === "case" ? [icons.box()] : [who === "left" ? "L" : "R"]));
    },
    update(battery: number | null, charges: boolean) {
      el.classList.toggle("low", battery !== null && battery <= LOW && !charges);
      el.classList.toggle("charging", charges && battery !== null);
      // At 0 a round line end would still show a dot.
      part.style.strokeDasharray = `${battery ?? 0} 200`;
      part.style.visibility = battery ? "" : "hidden";
      say(value, battery === null ? "–" : `${battery}%`);
      say(charging, battery === null ? "no signal" : charges ? "charging" : "");
    },
  };
}

/**
 * The case and earbuds with their batteries. When an earbud leaves or joins the case, the old
 * state fades out and the new one fades in, as on the iPhone; plain level changes just happen.
 *
 * `hint`: what to say instead of the batteries when there is nothing to show them of. Without it the
 * last word of the pair stays.
 */
export async function hero(motion: Motion, note: Bridge["note"], hint?: (s: State) => string | null): Promise<Part & { start(): void; rest(): void }> {
  const stage = h("div", { class: "stage" });
  const [one, two, box] = [level(), level(), level()];
  const flat = h("div", { class: "flat" });
  const empty = h("p", { class: "empty" });
  const el = h("div", { class: "hero" }, stage, flat, h("dl", { class: "levels" }, one.el, two.el, box.el), empty);
  const art = await createArt(stage, motion, note);
  const may = calm();
  let next: Pair | null = null;
  let says: string | null = null;
  let kind: Pick<Kind, "form" | "shape"> = { form: "buds", shape: "pro" };
  let started = false;
  /** The way out of the old arrangement, and when to look again whether a new one has to come. */
  let out: Animation | null = null;
  let wait = 0;

  const key = (at: Places) => JSON.stringify([at, next === null, says !== null]);
  function fill() {
    const p = next;
    if (kind.form === "buds") art.update(p);
    one.update(p?.left.battery ?? null, p?.left.charging ?? false);
    two.update(p?.right.battery ?? null, p?.right.charging ?? false);
    box.update(p?.case.battery ?? null, p?.case.charging ?? false);
  }
  function arrange() {
    clearTimeout(wait);
    out?.cancel();
    out = null;
    const at = places(next, kind);
    may.shows(key(at));
    el.classList.toggle("bare", says !== null);
    // The 3D pictures are of earbuds and their case.
    el.classList.toggle("one-piece", at.form !== "buds");
    if (at.form !== "buds") {
      art.rest();
      flat.replaceChildren(drawing(at.form));
    } else {
      art.wear(at.shape);
      art.place(at);
      if (started) art.start();
    }
    one.place(at.form !== "buds" ? "all" : at.split ? "left" : "pair", at.split ? at.left : at.pair, at.split);
    two.place("right", at.right, true);
    two.el.hidden = !at.split;
    box.place("case", at.case ?? 0, at.split);
    box.el.hidden = at.case === null;
    fill();
  }
  function change() {
    // On its way out already: what is new then comes in with it. Its timer has to live, or the card
    // stays empty until it is closed (0.8.0, handing back from the case).
    if (out) return;
    clearTimeout(wait);
    const later = may.ask(key(places(next, kind)), performance.now());
    if (later === null) return fill();
    if (!started) return arrange();
    // Until then the old one stays as it is: the new word does not fit into it.
    if (later) return void (wait = window.setTimeout(change, later));
    out = el.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 200, easing: "ease-in", fill: "forwards" });
    // Not when the animation says that it is over: it says so with the next picture, and a hidden
    // window or a PC that sleeps makes none.
    wait = window.setTimeout(() => {
      arrange();
      el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 700, easing: "ease-out" });
    }, 210);
  }

  return {
    el,
    start() {
      started = true;
      if (kind.form === "buds") art.start();
    },
    rest() {
      started = false;
      // Whatever was half-way, or still waited: the next time it begins with everything there.
      arrange();
      art.rest();
    },
    update(s) {
      // With nothing to say the pictures stand there, without numbers.
      says = (hint && hint(s)) || null;
      next = s.pair ?? (hint ? null : next);
      kind = s.kind;
      art.invite(unpaired(s));
      if (says) say(empty, says);
      change();
    },
  };
}

/** `press`: what Enter does. Not Disconnect: that has to be meant. */
export function mainButton(app: Bridge, popup = false): Part & { press(): void } {
  let does: Action["does"] = null;
  let shown = "";
  const face = h("span");
  const button = h(
    "button",
    {
      type: "button",
      class: "main",
      click: (e: Event) => {
        // `performance.timeOrigin` drifts from the clock of the PC when it sleeps.
        const at = Date.now() - (performance.now() - e.timeStamp);
        if (does === "connect") app.connect(at);
        else if (does === "disconnect") app.disconnect(at);
        else if (does === "bluetooth") app.openBluetoothSettings();
      },
    },
    face,
  );
  return {
    el: h("div", { class: "actions" }, button),
    press: () => void (does !== "disconnect" && button.click()),
    update(s) {
      const a = action(s, popup);
      does = a.does;
      // Not `disabled`: that would throw keyboard focus out of the button.
      button.setAttribute("aria-disabled", String(a.does === null));
      if (shown === a.label + a.look) return;
      if (shown) face.animate([{ opacity: 0, transform: "scale(0.9)" }, { opacity: 1, transform: "none" }], { duration: 260, easing: "ease-out" });
      shown = a.label + a.look;
      button.dataset.look = a.look;
      const icon = a.look === "busy" ? icons.spinner() : a.look === "done" ? icons.check() : null;
      // The line under the name already says it.
      if (icon) face.replaceChildren(icon, h("span", { class: "spoken" }, a.label));
      else face.replaceChildren(a.label);
    },
  };
}
