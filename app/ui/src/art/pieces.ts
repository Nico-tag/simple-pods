/**
 * Headphones in one piece, drawn flat: a headband with two cups, and two earbuds on a band. They
 * stand for every model of their kind and are drawn for this app: no product was traced.
 */
import { svg } from "../dom";
import type { Kind } from "../state";

const shades = `<defs>
  <linearGradient id="shell" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="var(--shell-light)"/><stop offset="0.55" stop-color="var(--shell)"/><stop offset="1" stop-color="var(--shell-shade)"/></linearGradient>
  <linearGradient id="pad" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="var(--pad)"/><stop offset="1" stop-color="var(--pad-shade)"/></linearGradient>
</defs>`;

const twice = (half: string, width: number) => `${half}<g transform="matrix(-1 0 0 1 ${width} 0)">${half}</g>`;

/** From the front: the cups are seen from their narrow side, the pads face each other. */
const headphones = `<svg viewBox="0 0 150 132">${shades}
  <path d="M31 72C31 38 48 14 75 14s44 24 44 58" fill="none" stroke="var(--shell-shade)" stroke-width="8" stroke-linecap="round"/>
  <path d="M31 72C31 38 48 13 75 13s44 25 44 59" fill="none" stroke="var(--shell)" stroke-width="5.5" stroke-linecap="round"/>
  <path d="M42 34C49 21.500 60 14.500 75 14.500s26 7 33 19.500" fill="none" stroke="url(#pad)" stroke-width="10.500" stroke-linecap="round"/>
  ${twice(
    `<rect x="28.300" y="56" width="5.400" height="22" rx="2.700" fill="var(--shell-shade)"/>
     <rect x="37" y="69" width="13" height="47" rx="6.500" fill="url(#pad)"/>
     <rect x="20" y="66" width="21" height="53" rx="10.500" fill="url(#shell)"/>`,
    150,
  )}</svg>`;

/** Hanging as it would around a neck. */
const neckband = `<svg viewBox="0 0 150 132">${shades}
  <path d="M50 45C22 62 18 116 75 117s53-55 25-72" fill="none" stroke="var(--shell-shade)" stroke-width="4.500" stroke-linecap="round"/>
  <path d="M50 44.500C22 61.500 18 115 75 116s53-54.500 25-71.500" fill="none" stroke="var(--shell)" stroke-width="2.800" stroke-linecap="round"/>
  ${twice(
    `<rect x="24" y="78" width="11" height="29" rx="5.500" transform="rotate(-16 29 92)" fill="url(#shell)"/>
     <g transform="rotate(-24 52 36)"><rect x="54" y="26" width="14" height="19" rx="7" fill="url(#pad)"/><rect x="38" y="24" width="21" height="23" rx="8" fill="url(#shell)"/></g>`,
    150,
  )}</svg>`;

export function drawing(form: Exclude<Kind["form"], "buds">): SVGElement {
  return svg(form === "headphones" ? headphones : neckband);
}
