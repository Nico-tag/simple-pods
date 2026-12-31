/** Without WebGL: four pictures of each of our own models, facing front. Made by models/stills.cjs. */
import type { Shape } from "../state";
import type { Art } from ".";
import { ALONE, FOOT, GAP, MIDDLE, SIZE } from "../places";

const files = import.meta.glob<string>("./stills/*.webp", { eager: true, import: "default", query: "?url" });
const of = (shape: Shape, what: "case" | "case-open" | "left" | "right") => files[`./stills/${shape}-${what}.webp`]!;

export function createStill(stage: HTMLElement): Art {
  let shape: Shape = "pro";
  let open = false;
  let invites = false;
  const add = () => {
    const i = new Image();
    i.style.position = "absolute";
    i.style.translate = "-50% 0";
    return i;
  };
  const [l, r, c] = [add(), add(), add()];
  const show = () => {
    l.src = of(shape, "left");
    r.src = of(shape, "right");
    c.src = of(shape, open || invites ? "case-open" : "case");
  };
  show();
  // The pictures are 2.4 (earbud) and 5 x 5 (case) units large, with the same foot as in 3D.
  c.style.cssText += `width:${5 * SIZE}px;bottom:${MIDDLE - 2 * SIZE}px`;
  stage.replaceChildren(l, r, c);
  return {
    place(at) {
      const zoom = at.case === null ? ALONE : 1;
      const half = ((at.split ? GAP.split : GAP.together) * zoom) / 2;
      for (const bud of [l, r]) {
        bud.style.width = `${2.4 * SIZE * zoom}px`;
        bud.style.bottom = `${FOOT - 0.2 * SIZE * zoom}px`;
      }
      l.style.left = `calc(${at.pair * 100}% - ${half}px)`;
      r.style.left = `calc(${at.pair * 100}% + ${half}px)`;
      c.style.left = `${(at.case ?? 0) * 100}%`;
      c.style.display = at.case === null ? "none" : "";
    },
    update(p) {
      if (p?.lid !== "unknown") open = p?.lid === "open";
      show();
      l.style.opacity = p?.left.battery === null ? "0.28" : "1";
      r.style.opacity = p?.right.battery === null ? "0.28" : "1";
    },
    wear(to) {
      shape = to;
      show();
    },
    invite(on) {
      invites = on;
      show();
    },
    start() {},
    rest() {},
  };
}
