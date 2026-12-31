/** Stands in for the app while working on the UI in a browser: `?view=popup&mock=connecting`. */
import type { Reporter } from "./report";
import type { Installer } from "./setup";
import type { Bridge, Look, Pair, State } from "./state";

const inCase: Pair = {
  left: { battery: 100, charging: true, in_ear: false },
  right: { battery: 100, charging: true, in_ear: false },
  case: { battery: 60, charging: false },
  lid: "open",
  any_in_case: true,
  both_in_case: true,
  link: "disconnected",
};
const worn: Pair = {
  left: { battery: 70, charging: false, in_ear: true },
  right: { battery: 70, charging: false, in_ear: true },
  case: { battery: null, charging: false },
  lid: "not_in_case",
  any_in_case: false,
  both_in_case: false,
  link: "music",
};

/** Headphones in one piece. */
const whole: Pair = { ...worn, left: { battery: 80, charging: false, in_ear: true }, right: { battery: 80, charging: false, in_ear: true } };

const base: State = {
  app: "Simple-pods",
  version: "0.8.2",
  name: "Nora’s AirPods Pro",
  bluetooth: "on",
  audio: "disconnected",
  phase: "idle",
  attempt: 0,
  repairing: false,
  holding: false,
  at_settings: false,
  waits: false,
  lingers: false,
  stuck: false,
  slow_again: false,
  pair: inCase,
  kind: { form: "buds", shape: "pro", wear: true, tested: true, airpods: true },
  settings: {
    popup: true,
    pause_on_remove: true,
    resume_on_return: true,
    hand_back_on_sleep: true,
    back_on_wake: false,
    take_for_media: false,
    auto_hand_back: false,
    unused_minutes: 3,
    silent_minutes: 30,
    start_with_windows: false,
    look: (new URLSearchParams(location.search).get("look") ?? "light") as Look,
    device: null,
  },
  devices: [],
};

const states: Record<string, Partial<State>> = {
  case: {},
  shut: { pair: { ...inCase, lid: "closed" } },
  connecting: { phase: "connecting", attempt: 1 },
  again: { phase: "connecting", attempt: 2 },
  slow: { phase: "connecting", attempt: 3, pair: { ...worn, link: "idle" } },
  slower: { phase: "connecting", attempt: 3, slow_again: true, pair: { ...worn, link: "idle" } },
  repairing: { phase: "connecting", attempt: 1, repairing: true },
  connected: { audio: "connected", pair: { ...inCase, link: "idle" } },
  failed: { phase: "connect_failed" },
  low: {
    pair: {
      ...inCase,
      left: { battery: 10, charging: false, in_ear: false },
      right: { battery: 100, charging: true, in_ear: false },
      case: { battery: 20, charging: true },
    },
  },
  one: {
    pair: { ...inCase, left: { battery: 100, charging: false, in_ear: false }, both_in_case: false },
  },
  lost: {
    pair: { ...inCase, right: { battery: null, charging: false, in_ear: false }, both_in_case: false },
  },
  long: { name: "Maximiliana’s extremely long AirPods Pro name" },
  worn: { audio: "connected", pair: worn },
  letting: { audio: "connected", phase: "disconnecting", pair: worn },
  holding: { audio: "connected", phase: "disconnecting", holding: true, pair: worn },
  taking: { phase: "connecting", attempt: 1, pair: { ...worn, link: "idle" } },
  untaken: { phase: "connect_failed", pair: { ...worn, link: "idle" } },
  called: { phase: "call_elsewhere", pair: { ...worn, link: "call" } },
  handing: { phase: "handing_back", pair: worn },
  lingering: { phase: "handing_back", lingers: true, pair: worn },
  waiting: { phase: "handing_back", lingers: true, waits: true, pair: worn },
  twice: { phase: "released", stuck: true, pair: worn },
  handed: { phase: "handed_back", pair: worn },
  released: { phase: "released", pair: { ...worn, link: "disconnected" } },
  stuck: { phase: "disconnect_failed", audio: "connected", pair: worn },
  elsewhere: { pair: worn },
  uneven: { audio: "connected", pair: { ...worn, left: { battery: 60, charging: false, in_ear: false } } },
  away: { pair: null },
  unreached: { pair: null, phase: "connect_failed" },
  reaching: { pair: null, phase: "connecting", attempt: 1 },
  unpaired: { audio: "not_paired", pair: null, name: "" },
  off: { bluetooth: "off", pair: null },
  missing: { bluetooth: "missing", pair: null },
  max: { name: "Nora’s AirPods Max", audio: "connected", pair: whole, kind: { form: "headphones", shape: "pro", wear: true, tested: false, airpods: true } },
  solo: { name: "Beats Solo 4", pair: { ...whole, link: "idle" }, kind: { form: "headphones", shape: "pro", wear: false, tested: false, airpods: false } },
  flex: { name: "Beats Flex", pair: { ...whole, link: "disconnected" }, kind: { form: "neckband", shape: "pro", wear: false, tested: false, airpods: false } },
  // The same two with their case, for pictures.
  four_open: { name: "Nora’s AirPods 4", kind: { form: "buds", shape: "short", wear: true, tested: false, airpods: true } },
  buds_open: { name: "Beats Studio Buds", kind: { form: "buds", shape: "round", wear: false, tested: false, airpods: false } },
  four: { name: "Nora’s AirPods 4", audio: "connected", pair: worn, kind: { form: "buds", shape: "short", wear: true, tested: false, airpods: true } },
  two: { name: "Nora’s AirPods", pair: inCase, kind: { form: "buds", shape: "tall", wear: true, tested: false, airpods: true } },
  buds: { name: "Beats Studio Buds", audio: "connected", pair: { ...worn, left: { battery: 70, charging: false, in_ear: false }, right: { battery: 70, charging: false, in_ear: false } }, kind: { form: "buds", shape: "round", wear: false, tested: false, airpods: false } },
  gone: { name: "Nora’s AirPods Max", pair: null, kind: { form: "headphones", shape: "pro", wear: true, tested: false, airpods: true } },
  many: {
    audio: "connected",
    pair: worn,
    devices: [
      { id: "a", name: "Nora’s AirPods Pro" },
      { id: "b", name: "Studio AirPods" },
    ],
  },
};

/** `?view=setup`, with `&mock=update` or `&mock=broken`. */
/** `?view=report&mock=`: `page` has one on GitHub, `form` one elsewhere, `fails` one that does not open, anything else none. */
export function mockReport(): Reporter {
  const which = new URLSearchParams(location.search).get("mock");
  const later = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
  const look = new URLSearchParams(location.search).get("look");
  return {
    state: async () => ({ app: "Simple-pods", look: (look ?? "light") as Look, page: which === "form" ? "form" : which === "page" || which === "fails" ? "github" : null, text: "" }),
    log: async () => Array.from({ length: 1500 }, (_, i) => `${1798651460643 + i * 700} air: right says 0b 99 8f 10 00 0${i % 2 ? 4 : 5} at -6${i % 9} dBm`).join("\n"),
    keep: () => {},
    page: async () => {
      await later(900);
      if (which === "fails") throw "The file is saved, but the page did not open";
      return true;
    },
    save: async () => (await later(300), true),
    close: () => console.info("close"),
  };
}

export function mockSetup(): Installer {
  const which = new URLSearchParams(location.search).get("mock");
  return {
    state: async () => ({ app: "Simple-pods", version: "0.8.2", installed: which === "update" ? "0.6.0" : null, former: which === "update" ? "Budtray" : null, start_with_windows: true, look: base.settings.look }),
    install: async () => {
      await new Promise((done) => setTimeout(done, 500));
      if (which === "broken") throw "The old version is still open (Access is denied.)";
    },
    open: async () => console.info("open"),
    quit: () => console.info("quit"),
  };
}

export function mock(): Bridge {
  const which = new URLSearchParams(location.search).get("mock") ?? "case";
  let state: State = structuredClone({ ...base, ...states[which] });
  let app: Parameters<Bridge["listen"]>[0] | undefined;
  const change = (part: Partial<State>) => app?.state((state = { ...state, ...part }));
  // For the pictures and the film: `window.change({ phase: "connecting" })`.
  Object.assign(window, { change, enter: () => app?.enter(), leave: () => app?.leave(), states });
  const log = (...what: unknown[]) => {
    (window as unknown as { calls: unknown[] }).calls ??= [];
    (window as unknown as { calls: unknown[] }).calls.push(what);
  };
  return {
    state: async () => state,
    listen: async (to) => void (app = to),
    ready: (h) => {
      log("ready", h);
      if (!new URLSearchParams(location.search).has("hold")) setTimeout(() => app?.enter(), 50);
    },
    drawn: () => log("drawn"),
    connect: () => {
      log("connect");
      change({ phase: "connecting", attempt: 1 });
      setTimeout(() => change({ phase: "idle", attempt: 0, audio: "connected" }), 1600);
    },
    disconnect: () => {
      log("disconnect");
      change({ phase: "disconnecting" });
      setTimeout(() => change({ phase: "handing_back", audio: "disconnected" }), 700);
      setTimeout(() => change({ phase: "handed_back" }), 3000);
    },
    close: () => {
      log("close");
      app?.leave();
    },
    quit: () => log("quit"),
    report: () => console.info("report"),
    saveLog: async () => true,
    openBluetoothSettings: () => log("bluetooth"),
    note: (text) => console.info(text),
    set: (key, value) => {
      log("set", key, value);
      change({ settings: { ...state.settings, [key]: value } });
    },
  };
}
