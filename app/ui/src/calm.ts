/**
 * When the pictures may be arranged anew, which takes a fade out and in. The two earbuds speak by turns
 * and do not always say the same, and up to 0.5.7 every change of their word was a fade: in the seventh
 * test on the laptop the pictures came and went without end.
 *
 * Something new is shown at once: somebody took one out. What was there a moment ago has to stay for a
 * while first.
 */

const A_MOMENT = 4000;
const HOLD = 1500;

export interface Calm {
  /** Ms to wait before `key` may be shown, 0 for now, null if it is shown already. */
  ask(key: string, now: number): number | null;
  /** This one is on screen now. */
  shows(key: string): void;
}

export function calm(): Calm {
  let shown = "";
  let last = "";
  let since = 0;
  let known = false;
  /** When each was said last, up to the one before this. */
  const said = new Map<string, number>();
  return {
    ask(key, now) {
      if (key !== last) {
        said.set(last, now);
        known = now - (said.get(key) ?? -Infinity) < A_MOMENT;
        [last, since] = [key, now];
      }
      if (key === shown) return null;
      return known ? Math.max(0, since + HOLD - now) : 0;
    },
    shows(key) {
      shown = last = key;
    },
  };
}
