/** F6 goes from part to part of the window, as in many desktop programs, so that nobody has to pass every atom with Tab. */

const PARTS = ".bar, .tour, #side-left, .view-list, .view:not([inert]), #side-right .section, .help, .start";
const FOCUSABLE = 'a[href], button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])';

const last = new WeakMap<Element, HTMLElement>();

document.addEventListener("focusin", e => {
  const part = (e.target as Element).closest?.(PARTS);
  if (part && e.target instanceof HTMLElement) last.set(part, e.target);
});

/** Moves the focus to the next part, to where it was there before. False if there is none. */
export function nextPart(back: boolean): boolean {
  if (document.querySelector("[role=dialog]")) return false;
  const parts = [...document.querySelectorAll<HTMLElement>(PARTS)].filter(
    p => p.offsetParent !== null || getComputedStyle(p).position === "fixed",
  );
  const now = parts.findIndex(p => p.contains(document.activeElement));
  for (let i = 1; i <= parts.length; i++) {
    const start = now < 0 && back ? 0 : now;
    const part = parts[(start + (back ? -i : i) + 2 * parts.length) % parts.length];
    if (!part) continue;
    const before = last.get(part);
    const target = before?.isConnected && part.contains(before) ? before : part.querySelector<HTMLElement>(FOCUSABLE);
    if (!target) continue;
    target.focus({ focusVisible: true } as FocusOptions);
    return true;
  }
  return false;
}
