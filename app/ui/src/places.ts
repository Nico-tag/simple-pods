/** Where things stand on the card, as a share of its width. */
import type { Kind, Pair } from "./state";

export interface Places {
  /** A ring for each earbud, and everything stands still. Otherwise the pair is one thing. */
  split: boolean;
  pair: number;
  left: number;
  right: number;
  /** Null: the case is out of reach and is not shown. The pair is larger then. */
  case: number | null;
  form: Kind["form"];
  shape: Kind["shape"];
}

export function places(p: Pair | null, kind: Pick<Kind, "form" | "shape"> = { form: "buds", shape: "pro" }): Places {
  const { form, shape } = kind;
  if (form !== "buds") return { form, shape, split: false, pair: 0.5, left: 0.5, right: 0.5, case: null };
  const split = !!p && (p.left.battery !== p.right.battery || p.left.charging !== p.right.charging);
  const box = !p || p.any_in_case || p.case.battery !== null;
  return box
    ? { form, shape, split, pair: split ? 0.3105 : 0.322, left: 0.226, right: 0.395, case: 0.666 }
    : { form, shape, split, pair: 0.5, left: 0.392, right: 0.608, case: null };
}

/** Sizes on the card in CSS pixels: 0.87 of the iPhone's points. */
export const SIZE = 29; // one unit of the models
export const FOOT = 23; // the stems end this far above the bottom of the picture
export const MIDDLE = 54; // the same for the middle of the closed case
export const GAP = { together: 53.7, split: 65.6 }; // between the two stems
export const ALONE = 1.32; // how much larger the pair is without the case
