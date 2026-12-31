/** The card and the small window: shown and hidden many times, always with the same page. */
import { connectBridge } from "./bridge";
import { flyout } from "./flyout";
import { hold } from "./hold";
import type { Part } from "./parts";
import { popup } from "./popup";
import type { State } from "./state";

export interface View extends Part {
  /** The page that gives the card its height. */
  page(): HTMLElement;
  /** On screen: the pictures may move. */
  start(): void;
  /** Off screen: back to how it looks at the beginning. */
  rest(): void;
}

/** Longer than both exits in layout.css. */
const GONE_AFTER = 400;

export async function pane(card: HTMLElement, isPopup: boolean) {
  const app = await connectBridge();
  addEventListener("error", (e) => app.note(`error: ${e.message}`));
  addEventListener("unhandledrejection", (e) => app.note(`error: ${e.reason}`));
  const body = document.body.classList;
  const view = await (isPopup ? popup : flyout)(card, app);
  let resting = 0;

  /** The window stays when it closes, so this happens many times. */
  function enter() {
    clearTimeout(resting);
    // Two frames: the first one is on its way to the screen when the second one starts.
    requestAnimationFrame(() => requestAnimationFrame(() => app.drawn()));
    if (body.contains("shown")) return;
    // The way in begins where the card is now, so the browser has to know where that is.
    card.getBoundingClientRect();
    body.remove("leaving", "thrown");
    body.add("shown");
    view.start();
    if (!isPopup) card.focus({ preventScroll: true });
  }

  function leave() {
    body.replace("shown", "leaving");
    dispatchEvent(new Event("leave"));
    resting = window.setTimeout(() => {
      body.remove("leaving", "thrown");
      view.rest();
      measure();
    }, GONE_AFTER);
  }

  let told = 0;
  function measure() {
    const height = view.page().offsetHeight;
    card.style.height = `${height}px`;
    const around = getComputedStyle(document.body);
    const whole = Math.ceil(height + parseFloat(around.paddingTop) + parseFloat(around.paddingBottom));
    if (whole !== told) app.ready((told = whole));
  }

  const update = (s: State) => {
    document.documentElement.dataset.look = s.settings.look;
    view.update(s);
  };
  await app.listen({
    state(s) {
      update(s);
      if (told && !body.contains("shown")) measure();
    },
    enter,
    leave,
  });
  update(await app.state());
  await document.fonts.ready;

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") app.close();
  });
  if (isPopup) hold(card, () => app.close());
  // The empty part of the window counts as "outside". What is further away the app sees itself.
  document.addEventListener("pointerdown", (e) => {
    if (!card.contains(e.target as Node)) app.close();
  });
  document.addEventListener("contextmenu", (e) => e.preventDefault());
  measure();
}
