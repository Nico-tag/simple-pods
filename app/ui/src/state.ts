/** What the app sends to its windows. Mirrors `View` in src-tauri/src/view.rs. */
export interface Pod {
  battery: number | null;
  charging: boolean;
  in_ear: boolean;
}

export interface Pair {
  left: Pod;
  right: Pod;
  case: { battery: number | null; charging: boolean };
  lid: "open" | "closed" | "not_in_case" | "unknown";
  any_in_case: boolean;
  both_in_case: boolean;
  link: "disconnected" | "idle" | "music" | "call" | "ringing" | "hanging_up" | "unknown";
}

/** Which of the 3D pictures stands for a pair of earbuds. */
export type Shape = "pro" | "short" | "tall" | "round";

/** How the chosen model is built and what it can say. Mirrors `Kind` in crates/core/src/models.rs. */
export interface Kind {
  form: "buds" | "headphones" | "neckband";
  shape: Shape;
  /** It says whether it is worn. */
  wear: boolean;
  tested: boolean;
  airpods: boolean;
}

export type Phase =
  | "idle"
  | "connecting"
  | "connect_failed"
  | "call_elsewhere"
  | "disconnecting"
  | "handing_back"
  | "handed_back"
  | "released"
  | "disconnect_failed";

export type Look = "light" | "dark" | "system";

export interface Settings {
  popup: boolean;
  pause_on_remove: boolean;
  resume_on_return: boolean;
  /** The PC sleeps or shuts down: the iPhone gets them, worn or not. */
  hand_back_on_sleep: boolean;
  /** Awake again, it takes back what was here before. */
  back_on_wake: boolean;
  /** Music or a video starts here, and they are in the ears. */
  take_for_media: boolean;
  /** After so many minutes, whichever is over first: nobody uses this PC and it is silent; it is silent. */
  auto_hand_back: boolean;
  unused_minutes: number;
  silent_minutes: number;
  start_with_windows: boolean;
  look: Look;
  device: string | null;
}

export interface State {
  app: string;
  version: string;
  name: string;
  bluetooth: "on" | "off" | "missing";
  audio: "not_paired" | "disconnected" | "connected";
  phase: Phase;
  /** Which try to connect this is, from 1; 0 when not connecting. */
  attempt: number;
  /** Windows' sound output for the pair was gone and is being switched on again. */
  repairing: boolean;
  /** They go in some seconds: handed back too soon after they came, the iPhone does not take them. */
  holding: boolean;
  /** Let go some seconds ago, and no other device has taken them yet. */
  waits: boolean;
  /** Handing back takes longer than usual. */
  lingers: boolean;
  /** Handed back twice in a row, and nobody took them. */
  stuck: boolean;
  /** The Connect before this one took over 15 s as well. */
  slow_again: boolean;
  pair: Pair | null;
  kind: Kind;
  /** The window was asked for with its settings. */
  at_settings: boolean;
  settings: Settings;
  devices: { id: string; name: string }[];
}

export type Setting = keyof Settings;

export interface Bridge {
  state(): Promise<State>;
  /** Resolves when the app's messages will arrive. */
  listen(to: {
    state(s: State): void;
    /** The window is on screen, or stays after all: play the entrance. */
    enter(): void;
    /** The window is about to go: play the exit. */
    leave(): void;
  }): Promise<void>;
  /** Drawn and measured: the app may show the window. Again when the height changes. */
  ready(height: number): void;
  /** The first picture of the entrance is on screen. */
  drawn(): void;
  /** `at`: when the click happened, in ms since 1970, so that the log can tell the way here. */
  connect(at: number): void;
  disconnect(at: number): void;
  close(): void;
  quit(): void;
  openBluetoothSettings(): void;
  /** The window for a bug or an idea. */
  report(): void;
  /** Asks where to put a copy of the log. Rejects with a sentence. */
  saveLog(): Promise<boolean>;
  set(key: Setting, value: boolean | string | number): void;
  /** A line for the app's log. */
  note(text: string): void;
}
