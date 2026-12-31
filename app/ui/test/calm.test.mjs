// When the pictures may fade. `CALM=<file>` tries another version.
import assert from "node:assert/strict";
import test from "node:test";

const { calm } = await import(process.env.CALM ?? "../src/calm.ts");

/** Says `word(t)` every `each` ms, as the page does it, and counts the fades. */
function run(word, until, each = 250) {
  const may = calm();
  may.shows("a");
  const fades = [];
  let shown = "a";
  for (let t = 10_000; t < 10_000 + until; t += each) {
    if (may.ask(word(t - 10_000), t) === 0) {
      may.shows((shown = word(t - 10_000)));
      fades.push(t - 10_000);
    }
  }
  return { fades, shown };
}

test("one is taken out: shown at once", () => {
  assert.deepEqual(run((t) => (t < 1000 ? "a" : "b"), 10_000), { fades: [1000], shown: "b" });
});

test("the two do not agree, for a minute: one fade at most, and then peace", () => {
  for (const each of [100, 250, 700, 1400]) {
    const { fades } = run((t) => ((t / each) % 2 < 1 ? "b" : "a"), 60_000, each);
    assert.ok(fades.length <= 1, `${each} ms: ${fades}`);
  }
});

test("and when they agree again, that is shown", () => {
  const { shown, fades } = run((t) => (t < 8000 ? "ab"[(t / 250) % 2] : "c"), 12_000);
  assert.equal(shown, "c");
  assert.ok(fades.at(-1) <= 9_500 && fades.length <= 2, String(fades));
});

test("one out, and the other one a second later: both shown at once", () => {
  assert.deepEqual(run((t) => (t < 1000 ? "a" : t < 2000 ? "b" : "c"), 10_000), { fades: [1000, 2000], shown: "c" });
});
