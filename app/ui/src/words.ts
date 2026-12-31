/** Every sentence that depends on the state, in one place. */
import type { State } from "./state";

/** What to call them. */
const them = (s: State) => (s.kind.airpods ? "AirPods" : "headphones");

/** What ended it on 12-28, in this order. The case without the iPhone before it failed three times of
 * four: laptop test 6. */
const TWICE = "Pick them on your iPhone, then close them in the case for half a minute.";

export function status(s: State): string {
  if (s.bluetooth === "missing") return "This PC has no Bluetooth";
  if (s.bluetooth === "off") return "Bluetooth is off";
  if (s.audio === "not_paired") return "Pair your AirPods with this PC";
  switch (s.phase) {
    case "connecting":
      if (s.repairing) return "Switching the sound on…";
      // Seven times in a row Windows had the sound only 21 to 31 s after the click: laptop test 7.
      // Bluetooth off and on ended that, and starting the app anew did not.
      if (s.attempt > 2 && s.slow_again) return "Still connecting. If it’s always this slow, turn Bluetooth off and on.";
      return s.attempt > 2 ? "Still connecting. Windows can take half a minute." : s.attempt === 2 ? "Still connecting…" : "Connecting…";
    case "disconnecting":
      // Handed back right after they came: the iPhone does not take them before that.
      return s.holding ? "Handing back in a few seconds…" : "Handing back…";
    case "connect_failed":
      if (s.pair?.both_in_case) return "Couldn’t connect. Keep the lid open.";
      // Heard, so they are near. Bluetooth off and on ended it on 12-29, and nothing before that did.
      return s.pair ? "Couldn’t connect. If it happens again, turn Bluetooth off and on." : `Can’t reach your ${them(s)}`;
    case "call_elsewhere":
      return "Stopped: your other device has a call";
    case "disconnect_failed":
      return "Windows didn’t let go. Try again.";
    case "handing_back":
      // Most take 1 to 5 s, and the slowest one took 18.7 s: laptop test 8. Advice comes after 24 s.
      if (s.stuck && s.kind.form === "buds") return TWICE;
      if (s.waits) return "Your iPhone hasn’t taken them yet. You can pick them there.";
      return s.lingers ? "Still handing back. An iPhone can take 20 seconds." : "Handing back…";
    case "handed_back":
      return "Your other device has them";
    case "released":
      if (s.stuck && s.kind.form === "buds") return TWICE;
      return s.kind.form === "buds" ? "No device has them. Connect, or pick them on your iPhone." : "Disconnected, not in use";
  }
  if (s.audio === "connected") return "Connected";
  // Not heard is not the same as not here: worn AirPods can stay silent for a while.
  if (!s.pair) return "Not connected";
  // Out of the case, and neither the iPhone nor this PC took them.
  if (s.pair.link === "disconnected" && (s.pair.left.in_ear || s.pair.right.in_ear)) return "No device has them";
  const held = s.pair.link !== "disconnected" && s.pair.link !== "unknown";
  return held ? "In use by another device" : "Ready to connect";
}

export function title(s: State): string {
  return s.audio === "not_paired" || !s.name ? s.app : s.name;
}

/** What to do when there is no battery to show. */
export function hint(s: State): string {
  if (s.bluetooth === "missing") return `${s.app} needs a Bluetooth adapter.`;
  if (s.bluetooth === "off") return `Turn Bluetooth on to use your ${them(s)} here.`;
  const one = s.kind.form !== "buds";
  if (s.phase === "connect_failed") return one ? "Turn them on, close to this PC." : "Open the case next to this PC, or put them in your ears.";
  if (s.audio === "connected" || s.phase !== "idle") return "";
  return one ? "Are they on? Just connect." : "Wearing them? Just connect. In the case? Open it first.";
}

/** Bluetooth works and Windows knows no AirPods: the first thing somebody new sees. */
export const unpaired = (s: State) => s.bluetooth === "on" && s.audio === "not_paired";

/** How to pair them, with a line for those a step does not fit. After Apple's page:
 * https://support.apple.com/guide/airpods/dev499c9718b/web. AirPods 4, 5 and Pro 3 have no button. */
export const PAIRING: [string, string?][] = [
  ["Put both AirPods in the case and leave the lid open."],
  ["Hold the button on its back for 5 seconds, until the light flashes white.", "No button? Double-tap the front of the case."],
  ["Open Bluetooth Settings below. Choose Add device, then Bluetooth, then your AirPods."],
];
export const PAIRED_ONCE = "Only once. They stay paired with your iPhone.";

/** The pair says it, not this app. Never a side: which one speaks changes. */
export function earRule(s: State): string {
  return s.kind.form === "buds" ? `Often works with only one: ${them(s)} don’t report both while music plays.` : "";
}

/** Under "Hand back when this PC sleeps", as it is set now. */
export function sleepRule(s: State): string {
  return s.settings.hand_back_on_sleep
    ? "And when it shuts down, also while you wear them."
    : "They stay on this PC until you press Hand Back or close them in the case. Windows still drops them in a sleep.";
}

/** Under "Take back when it wakes", as it is set now. What was with the iPhone before is not taken. */
export function wakeRule(s: State): string {
  if (s.settings.back_on_wake) return "If this PC had them, and they are in your ears. Never while your iPhone is playing or in a call.";
  return s.settings.hand_back_on_sleep
    ? "They stay with your iPhone. If Windows connects them all the same, they stay here until you press Hand Back."
    : "The app leaves that to Windows.";
}

/** Under "Take when something plays here". The rule is in crates/core/src/turns.rs. */
export const MEDIA_RULE = "Music or a video, with them in your ears. Never for a microphone, and never while your iPhone is playing or in a call.";

/** Under "Auto hand back". The rule is in crates/core/src/quiet.rs. */
export const QUIET_RULE = "To your iPhone, when you stop using this PC or its sound. Never while something plays or in a call.";

/** The next number up or down from this one: by one up to ten, then by five. */
export function step(minutes: number, up: boolean): number {
  const by = minutes < 10 || (minutes === 10 && !up) ? 1 : 5;
  const next = up ? Math.floor(minutes / by) * by + by : Math.ceil(minutes / by) * by - by;
  return Math.min(240, Math.max(1, next));
}

/** Something the app does to the PC, not only to them: so it is said where he can find it. Not on a
 * desktop: its keyboard may need Bluetooth to wake it. */
export const LAPTOP_RULE = "If they go into the case just before a laptop sleeps, its Bluetooth stays off until it wakes.";

export interface Action {
  label: string;
  does: "connect" | "disconnect" | "bluetooth" | null;
  /** `strong`, blue: brings them here. `quiet`, grey: gives them back. Always, so that the colour says which. */
  look: "strong" | "quiet" | "busy" | "done";
}

/** `popup`: that card only ever connects, so a double click on Connect cannot undo itself. */
export function action(s: State, popup = false): Action {
  if (s.bluetooth !== "on" || s.audio === "not_paired") return { label: "Bluetooth Settings", does: "bluetooth", look: "strong" };
  if (s.phase === "connecting") return { label: "Connecting", does: null, look: "busy" };
  if (s.phase === "disconnecting") return { label: "Handing back", does: null, look: "busy" };
  if (s.audio === "connected" && popup) return { label: "Connected", does: null, look: "done" };
  if (s.audio === "connected") return { label: "Hand Back to iPhone", does: "disconnect", look: "quiet" };
  if (s.phase === "connect_failed") return { label: "Try Again", does: "connect", look: "strong" };
  return { label: "Connect", does: "connect", look: "strong" };
}

/** Under "Bug or Idea". */
export function reportNote(s: { page: "github" | "form" | null }): string {
  if (s.page === "github") return "On GitHub, where everyone can read it";
  return s.page ? "Not public, only for the app’s makers" : "Saved as a file, for you to attach";
}

export const kilobytes = (bytes: number) => (bytes < 1024 ? "Under 1 KB" : `${Math.round(bytes / 1024)} KB`);
