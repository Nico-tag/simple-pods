/** The card that appears when the case opens. */
import { h, icons } from "./dom";
import { heading, hero, mainButton } from "./parts";
import type { Bridge } from "./state";
import type { View } from "./pane";

export async function popup(card: HTMLElement, app: Bridge): Promise<View> {
  const close = h("button", { type: "button", class: "round", "aria-label": "Close", click: () => app.close() }, icons.close());
  const head = heading(close);
  const pair = await hero({ turns: 5, opens: true }, app.note);
  const button = mainButton(app, true);
  const page = h("div", { class: "page" }, head.el, pair.el, button.el);
  card.append(page);
  return {
    el: card,
    page: () => page,
    start: pair.start,
    rest: pair.rest,
    update(s) {
      head.update(s);
      pair.update(s);
      button.update(s);
    },
  };
}
