// npm test: what the window says and what its button does. `WORDS=<file>` tries another version.
import assert from "node:assert/strict";
import test from "node:test";

const { action, earRule, kilobytes, MEDIA_RULE, reportNote, sleepRule, status, step, unpaired, wakeRule } = await import(process.env.WORDS ?? "../src/words.ts");

const pair = { model: 0x2027, link: "music", both_in_case: false };
const base = {
  app: "Simple-pods", name: "Nora’s AirPods Pro", bluetooth: "on", audio: "connected", phase: "idle", attempt: 0, repairing: false,
  pair, kind: { form: "buds", wear: true, tested: true, airpods: true },
};

test("here, the button hands them back, and there is no other word for it", () => {
  assert.deepEqual(action(base), { label: "Hand Back to iPhone", does: "disconnect", look: "quiet" });
  assert.equal(status(base), "Connected");
  assert.equal(status({ ...base, phase: "disconnecting" }), "Handing back…");
  assert.equal(action({ ...base, phase: "disconnecting" }).label, "Handing back");
});

test("connecting takes long: the window says that it goes on, and what helps if it fails", () => {
  const at = (attempt) => status({ ...base, audio: "disconnected", phase: "connecting", attempt });
  assert.deepEqual([at(1), at(2)], ["Connecting…", "Still connecting…"]);
  assert.match(at(3), /half a minute/);
  assert.equal(at(5), at(3));
  const again = { ...base, audio: "disconnected", phase: "connecting", slow_again: true };
  assert.match(status({ ...again, attempt: 3 }), /Bluetooth off and on/);
  assert.equal(status({ ...again, attempt: 1 }), "Connecting…");
  const failed = { ...base, audio: "disconnected", phase: "connect_failed" };
  assert.match(status(failed), /Bluetooth off and on/);
  assert.equal(status({ ...failed, pair: null }), "Can’t reach your AirPods");
  assert.equal(action(failed).label, "Try Again");
});

test("handed back right after they came: they stay for a few seconds, and the window says why it takes long", () => {
  const holds = { ...base, phase: "disconnecting", holding: true };
  assert.equal(status(holds), "Handing back in a few seconds…");
  assert.deepEqual(action(holds), { label: "Handing back", does: null, look: "busy" });
});

test("the switch for a sleep says what it does as it is set now", () => {
  const set = (on) => sleepRule({ ...base, settings: { hand_back_on_sleep: on } });
  assert.match(set(true), /shuts down.*while you wear them/);
  // His words: when it is off, they stay on this PC until he presses Hand Back.
  assert.match(set(false), /stay on this PC until you press Hand Back/);
  // Coming back after a sleep has a switch of its own.
  assert.doesNotMatch(set(false), /reconnect/);
});

test("minutes: one by one up to ten, then in fives, never below one", () => {
  const walk = (from, up, n) => Array.from({ length: n }, () => (from = step(from, up)));
  assert.deepEqual(walk(8, true, 5), [9, 10, 15, 20, 25]);
  assert.deepEqual(walk(20, false, 5), [15, 10, 9, 8, 7]);
  assert.deepEqual(walk(2, false, 3), [1, 1, 1]);
  assert.deepEqual([step(33, true), step(33, false), step(238, true)], [35, 30, 240]);
});

test("let go, and the iPhone takes its time: the window says who is waited for", () => {
  const gone = { ...base, audio: "disconnected", phase: "handing_back", waits: false };
  assert.equal(status(gone), "Handing back…");
  assert.equal(status({ ...gone, waits: true }), "Your iPhone hasn’t taken them yet. You can pick them there.");
  assert.equal(action({ ...gone, waits: true }).does, "connect");
});

test("twice in a row, and the window says what ended it: the iPhone first, then the case", () => {
  const gone = { ...base, audio: "disconnected", phase: "handing_back", waits: true, stuck: true };
  assert.match(status(gone), /iPhone.*in the case/);
  assert.match(status({ ...gone, phase: "released" }), /in the case/);
  assert.doesNotMatch(status({ ...gone, phase: "released", kind: { ...base.kind, form: "headphones" } }), /in the case/);
});

test("the settings say what the ear pause cannot do", () => {
  // Not a side: which of the two speaks changes. One-piece headphones have only one.
  assert.match(earRule(base), /only one/);
  assert.doesNotMatch(earRule(base), /left|right/i);
  assert.equal(earRule({ ...base, kind: { ...base.kind, form: "headphones" } }), "");
  assert.ok(earRule(base).length < 85, earRule(base));
});

test("worn, and neither the iPhone nor this PC has them", () => {
  const free = { ...base, audio: "disconnected", pair: { ...pair, link: "disconnected", left: { in_ear: true }, right: { in_ear: true } } };
  assert.equal(status(free), "No device has them");
  assert.equal(status({ ...free, pair: { ...free.pair, left: { in_ear: false }, right: { in_ear: false } } }), "Ready to connect");
});

test("a hand back that nobody took is not called done", () => {
  const free = { ...base, audio: "disconnected", phase: "released", pair: { ...pair, link: "disconnected" } };
  assert.match(status(free), /^No device has them\./);
  assert.equal(action(free).does, "connect");
});

test("after a sleep: the switch says who gets them, as it is set now", () => {
  const set = (back_on_wake, hand_back_on_sleep = true) => wakeRule({ ...base, settings: { back_on_wake, hand_back_on_sleep } });
  assert.match(set(true), /in your ears.*Never while your iPhone is playing or in a call/);
  assert.match(set(false), /stay with your iPhone/);
  // Handed back for the sleep or not: without that it is Windows' matter alone.
  assert.match(set(false, false), /Windows/);
});

test("what plays here takes them: the rule names his conditions", () => {
  assert.match(MEDIA_RULE, /in your ears/);
  assert.match(MEDIA_RULE, /Never for a microphone/);
  assert.match(MEDIA_RULE, /never while your iPhone is playing or in a call/);
});

test("no advice while the iPhone may still take them", () => {
  const gone = { ...base, audio: "disconnected", phase: "handing_back", lingers: true, waits: false };
  assert.match(status(gone), /20 seconds/);
  assert.doesNotMatch(status(gone), /pick/);
});

test("the bug report says where it goes, and how much goes along", () => {
  // Nobody should find out afterwards that it is public.
  assert.match(reportNote({ page: "github" }), /everyone can read/);
  assert.doesNotMatch(reportNote({ page: "form" }), /everyone|GitHub/);
  // No page yet: nothing may read as if it were sent.
  assert.equal(reportNote({ page: null }), "Saved as a file, for you to attach");
  assert.deepEqual([500, 1024, 524_288].map(kilobytes), ["Under 1 KB", "1 KB", "512 KB"]);
});

test("the steps for pairing only show when Bluetooth is on and nothing is paired", () => {
  const none = { ...base, audio: "not_paired", pair: null, name: "" };
  assert.equal(unpaired(none), true);
  assert.equal(unpaired({ ...none, bluetooth: "off" }), false);
  assert.equal(unpaired(base), false);
  assert.match(status(none), /Pair your AirPods/);
  assert.equal(action(none).does, "bluetooth");
});
