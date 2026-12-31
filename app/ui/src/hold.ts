/**
 * The card follows the finger or the mouse, and a pull or a flick downwards sends it away, as with
 * any sheet on the iPhone. Upwards it gives a little and comes back.
 */

/** Below this it is a click that slipped. */
const SLACK = 6;
/** Let go lower than this, or faster than this in px per ms, and it leaves. */
const FAR = 90;
const FAST = 0.5;
/** Speed is that of the last moments only. */
const RECENT = 80;

const give = (dy: number) => (dy > 0 ? dy : -10 * (1 - Math.exp(dy / 60)));

export function hold(card: HTMLElement, away: () => void) {
  const body = document.body.classList;
  let start: { id: number; y: number; from: number } | null = null;
  let path: { y: number; at: number }[] = [];

  function drop() {
    start = null;
    body.remove("held");
    // From here the way back, or the way out, takes over from where the card is.
    card.style.transform = "";
  }

  card.addEventListener("pointerdown", (e) => {
    if (!e.isPrimary || e.button !== 0 || !body.contains("shown")) return;
    if ((e.target as Element).closest("button")) return;
    // Caught while it still rises, it stays where it was caught.
    start = { id: e.pointerId, y: e.clientY, from: new DOMMatrix(getComputedStyle(card).transform).f };
    path = [{ y: e.clientY, at: e.timeStamp }];
  });
  card.addEventListener("pointermove", (e) => {
    if (e.pointerId !== start?.id) return;
    const dy = e.clientY - start.y;
    if (!body.contains("held")) {
      if (Math.abs(dy) < SLACK) return;
      card.setPointerCapture(e.pointerId);
      body.add("held");
    }
    path = [...path.filter((p) => e.timeStamp - p.at < RECENT), { y: e.clientY, at: e.timeStamp }];
    card.style.transform = `translateY(${give(start.from + dy).toFixed(1)}px)`;
  });
  card.addEventListener("pointerup", (e) => {
    if (e.pointerId !== start?.id) return;
    const held = body.contains("held");
    const dy = e.clientY - start.y;
    const since = e.timeStamp - path[0].at;
    const speed = since > 0 ? (e.clientY - path[0].y) / since : 0;
    if (held && speed > -FAST && (dy > FAR || (dy > SLACK && speed > FAST))) {
      body.add("thrown");
      start = null;
      away();
      // Should nobody answer, it comes back instead of hanging there.
      setTimeout(() => body.contains("shown") && drop(), 600);
    } else drop();
  });
  card.addEventListener("pointercancel", drop);
  addEventListener("leave", drop);
}
