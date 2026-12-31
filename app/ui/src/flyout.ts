/** The window behind the tray icon: status, battery, and the settings one step away. */
import { h, icons, say } from "./dom";
import type { View } from "./pane";
import { heading, hero, mainButton, type Part } from "./parts";
import type { Bridge, Look, Setting, State } from "./state";
import { LAPTOP_RULE, MEDIA_RULE, PAIRED_ONCE, PAIRING, QUIET_RULE, earRule, hint, sleepRule, step, unpaired, wakeRule } from "./words";

/** `about`: a line under the name that says what the switch does as it is set now. */
function toggle(app: Bridge, key: Setting, label: string, about?: HTMLElement) {
  const input = h("input", { type: "checkbox", role: "switch" });
  const name = h("span", {}, label);
  if (about) {
    about.id = `about-${key}`;
    input.setAttribute("aria-labelledby", (name.id = `name-${key}`));
    input.setAttribute("aria-describedby", about.id);
  }
  input.addEventListener("change", () => app.set(key, input.checked));
  return {
    el: h("label", { class: "row" }, about ? h("span", { class: "both" }, name, about) : name, input),
    input,
    name,
    update: (s: State) => void (input.checked = s.settings[key] === true),
  };
}

/** Three buttons in one, of which one is pressed. */
function looks(app: Bridge) {
  const names: [Look, string][] = [["light", "Light"], ["dark", "Dark"], ["system", "System"]];
  const parts = names.map(([look, label]) => {
    const input = h("input", { type: "radio", name: "look", value: look });
    input.addEventListener("change", () => app.set("look", look));
    return { look, input, el: h("label", {}, input, h("span", {}, label)) };
  });
  const choice = h("div", { class: "choices", role: "radiogroup", "aria-label": "Appearance" }, ...parts.map((p) => p.el));
  return {
    el: h("div", { class: "row" }, h("span", {}, "Appearance"), choice),
    update: (s: State) => parts.forEach((p) => (p.input.checked = p.look === s.settings.look)),
  };
}

/** A number of minutes, to type or to step through. */
function minutes(app: Bridge, key: "unused_minutes" | "silent_minutes", label: string) {
  let now = 0;
  const number = h("input", { type: "text", inputmode: "numeric", maxlength: "3", id: key });
  const set = (m: number) => {
    if (Number.isInteger(m) && m >= 1 && m <= 240) app.set(key, m);
    // What stands there is what counts, also after nonsense.
    else number.value = String(now);
  };
  const by = (up: boolean) => set(step(now, up));
  number.addEventListener("focus", () => number.select());
  number.addEventListener("change", () => set(Number(number.value.trim() || NaN)));
  number.addEventListener("keydown", (e) => {
    if (e.key === "Enter") number.blur();
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    by(e.key === "ArrowUp");
  });
  const button = (up: boolean) => h("button", { type: "button", "aria-label": `${up ? "More" : "Fewer"} minutes: ${label}`, click: () => by(up) }, up ? "+" : "−");
  return {
    el: h("div", { class: "row" }, h("label", { for: key }, label), h("span", { class: "count" }, button(false), number, "min", button(true))),
    update(s: State) {
      now = s.settings[key];
      if (document.activeElement !== number || Number(number.value) !== now) number.value = String(now);
    },
  };
}

const group = (...rows: HTMLElement[]) => h("div", { class: "group" }, ...rows);

function settings(app: Bridge, back: () => void): Part & { focus(): void } {
  const backButton = h("button", { type: "button", class: "round", "aria-label": "Back", click: back }, icons.back());
  const show = toggle(app, "popup", "Show card when case opens");
  const start = toggle(app, "start_with_windows", "Start with Windows");
  const about = h("small");
  const pause = toggle(app, "pause_on_remove", "Pause when you take one out", about);
  const resume = toggle(app, "resume_on_return", "Resume when you put it back");
  const rule = h("small");
  const leave = toggle(app, "hand_back_on_sleep", "Hand back when this PC sleeps", rule);
  const wakes = h("small");
  const wake = toggle(app, "back_on_wake", "Take back when it wakes", wakes);
  const media = toggle(app, "take_for_media", "Take when something plays here", h("small", {}, MEDIA_RULE));
  const look = looks(app);
  const auto = toggle(app, "auto_hand_back", "Auto hand back", h("small", {}, QUIET_RULE));
  const unused = minutes(app, "unused_minutes", "PC not in use");
  const silent = minutes(app, "silent_minutes", "No sound");
  const pick = h("select", { change: () => app.set("device", pick.value) });
  const which = h("span");
  const device = group(h("label", { class: "row" }, which, pick));
  // Only for headphones that say whether they are worn.
  const worn = h(
    "div",
    { class: "worn" },
    h("h2", {}, "Ear detection"),
    group(pause.el, resume.el),
  );
  const playing = group(media.el);
  const report = h("button", { type: "button", class: "row link", click: () => app.report() }, "Report a bug or an idea…");
  const log = h("button", { type: "button", class: "row link", click: () => void app.saveLog().catch((e) => app.note(`the log was not saved: ${e}`)) }, "Save the log…");
  const quit = h("button", { type: "button", class: "row quit", click: () => app.quit() });
  const asleep = h("p", { class: "note" }, LAPTOP_RULE);
  const [called, version] = [h("strong"), h("small")];
  const sign = h("div", { class: "about" }, icons.logo(), h("div", {}, called, version));
  let listed = "";

  return {
    el: h(
      "div",
      { class: "page settings" },
      h("nav", {}, backButton, sign),
      h(
        "div",
        { class: "lists" },
        h("h1", {}, "Settings"),
        device,
        group(show.el, start.el, look.el),
        worn,
        group(leave.el, wake.el),
        playing,
        group(auto.el, unused.el, silent.el),
        group(report, log),
        group(quit),
        asleep,
      ),
    ),
    focus: () => backButton.focus({ preventScroll: true }),
    update(s) {
      for (const t of [show, pause, resume, leave, wake, media, auto, unused, silent, start, look]) t.update(s);
      say(rule, sleepRule(s));
      say(wakes, wakeRule(s));
      // Both go by what is in the ears.
      wake.el.hidden = playing.hidden = !s.kind.wear;
      unused.el.hidden = silent.el.hidden = !s.settings.auto_hand_back;
      resume.input.disabled = !s.settings.pause_on_remove;
      say(about, earRule(s));
      about.hidden = !earRule(s);
      const one = s.kind.form !== "buds";
      show.el.hidden = one;
      say(pause.name, one ? "Pause when you take them off" : "Pause when you take one out");
      say(resume.name, one ? "Resume when you put them on" : "Resume when you put it back");
      worn.hidden = !s.kind.wear;
      say(which, s.kind.airpods ? "AirPods to use" : "Headphones to use");
      device.hidden = s.devices.length < 2;
      const key = JSON.stringify(s.devices);
      if (key !== listed) {
        listed = key;
        pick.replaceChildren(...s.devices.map((d) => h("option", { value: d.id }, d.name)));
      }
      if (s.settings.device) pick.value = s.settings.device;
      say(quit, `Quit ${s.app}`);
      const untested = !s.kind.tested && s.audio !== "not_paired";
      say(called, s.app);
      say(version, `Version ${s.version}${untested ? ". Not tested with your model yet." : ""}`);
    },
  };
}

export async function flyout(card: HTMLElement, app: Bridge): Promise<View> {
  const gear = h("button", { type: "button", class: "round", "aria-label": "Settings", click: () => open(true) }, icons.settings());
  const head = heading(gear);
  const usable = (s: State) => s.pair !== null && s.bluetooth === "on" && s.audio !== "not_paired";
  const pair = await hero({ turns: 2, opens: false }, app.note, (s) => (usable(s) ? null : hint(s)));
  const button = mainButton(app);
  const guide = h(
    "div",
    { class: "guide" },
    h("ol", {}, ...PAIRING.map(([text, or]) => h("li", {}, text, ...(or ? [h("small", {}, or)] : [])))),
    h("p", {}, PAIRED_ONCE),
  );
  // The steps stay while he clicks elsewhere, so they need a way to go.
  const close = h("button", { type: "button", class: "round leave", "aria-label": "Close", click: () => app.close() }, icons.close());
  const home = h("div", { class: "page home" }, close, head.el, pair.el, guide, button.el);
  const prefs = settings(app, () => open(false));
  let page: HTMLElement = home;
  let asked = false;

  function turn(on: boolean) {
    page = on ? prefs.el : home;
    card.classList.toggle("deep", on);
    home.inert = on;
    prefs.el.inert = !on;
    fit();
  }
  /** A line under a switch can be longer the other way round. */
  function fit() {
    const height = `${page.offsetHeight}px`;
    if (card.style.height !== height) card.style.height = height;
  }
  function open(on: boolean) {
    turn(on);
    if (on) prefs.focus();
    else gear.focus({ preventScroll: true });
  }
  prefs.el.inert = true;
  card.append(home, prefs.el);
  // Click the tray icon, press Enter: connected.
  card.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.repeat && e.target === card && page === home) button.press();
  });

  return {
    el: card,
    page: () => page,
    start: pair.start,
    rest() {
      turn(false);
      prefs.el.scrollTop = 0;
      pair.rest();
    },
    update(s) {
      head.update(s);
      home.classList.toggle("guided", unpaired(s));
      pair.update(s);
      button.update(s);
      prefs.update(s);
      // From the menu of the tray icon. Once: he can go back from there.
      if (s.at_settings && !asked) turn(true);
      asked = s.at_settings;
      // The steps make it taller, and go when the pair is there.
      fit();
    },
  };
}
