type Props = Record<string, string | boolean | ((e: Event) => void)>;

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  props: Props = {},
  ...children: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (typeof v === "function") el.addEventListener(k, v);
    else if (typeof v === "boolean") el.toggleAttribute(k, v);
    else el.setAttribute(k, v);
  }
  el.append(...children);
  return el;
}

export function svg(markup: string): SVGElement {
  const t = document.createElement("template");
  t.innerHTML = markup;
  const el = t.content.firstElementChild as SVGElement;
  el.setAttribute("aria-hidden", "true");
  return el;
}

/** Changes text only when it differs, so screen readers are not told twice. */
export function say(el: Element, text: string, fade = false) {
  if (el.textContent === text) return;
  if (fade && el.textContent) el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 280, easing: "ease-out" });
  el.textContent = text;
}

const line = (w: number) => `fill="none" stroke="currentColor" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"`;
export const icons = {
  /** The logo: one here, one there. From the launch thread, brand/app-icons/glyph-current-color.svg. */
  logo: () =>
    svg(`<svg viewBox="0 0 64 64" class="logo"><rect x="10" y="7" width="19" height="36" rx="9.5" fill="currentColor"/><rect x="37.5" y="23.5" width="14" height="31" rx="7" fill="none" stroke="currentColor" stroke-width="5"/></svg>`),
  close: () => svg(`<svg viewBox="0 0 16 16"><path ${line(1.7)} d="M4 4l8 8M12 4l-8 8"/></svg>`),
  back: () => svg(`<svg viewBox="0 0 16 16"><path ${line(1.9)} d="M9.8 3L4.8 8l5 5"/></svg>`),
  down: () => svg(`<svg viewBox="0 0 16 16" class="down"><path ${line(1.7)} d="M3.5 6l4.5 4.5L12.5 6"/></svg>`),
  settings: () =>
    svg(`<svg viewBox="0 0 16 16"><path ${line(1.5)} d="M2.5 5h5.2m4 0h1.8M2.5 11h1.8m4 0h5.2"/><circle ${line(1.5)} cx="9.7" cy="5" r="1.9"/><circle ${line(1.5)} cx="6.3" cy="11" r="1.9"/></svg>`),
  bolt: () => svg(`<svg viewBox="0 0 10 14" class="bolt"><path fill="currentColor" d="M6.3.6L.9 7.7c-.2.3 0 .7.3.7h3L3.4 13c-.1.5.5.8.8.4l5.1-6.8c.2-.3 0-.7-.4-.7H6.1L7.1 1c.1-.5-.5-.8-.8-.4z"/></svg>`),
  box: () =>
    svg(`<svg viewBox="0 0 16 12" class="box"><rect fill="var(--badge)" width="16" height="12" rx="4"/><path stroke="var(--on-badge)" stroke-width="0.9" stroke-linecap="round" d="M0 4.1h5m6 0h5"/><path stroke="var(--on-badge)" stroke-width="1.7" stroke-linecap="round" d="M5.6 4.1h4.8"/></svg>`),
  check: () => svg(`<svg viewBox="0 0 20 20" class="check"><path ${line(2.4)} pathLength="1" d="M4 10.6l4.2 4.2L16.2 5.6"/></svg>`),
  spinner: () =>
    svg(`<svg viewBox="0 0 20 20" class="spinner">${Array.from({ length: 8 }, (_, i) => `<path ${line(2)} opacity="${(0.2 + (0.8 * (i + 1)) / 8).toFixed(2)}" d="M10 2v4" transform="rotate(${i * 45} 10 10)"/>`).join("")}</svg>`),
};
