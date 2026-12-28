/** Colours of the theme as numbers, for the graphics card and the canvas. */
import { useEffect, useState } from "react";
import { usePreferences } from "../core/preferences";

export interface Colours {
  sea: string;
  sand: string;
  mark: string;
  soft: string;
  rule: string;
  /** The two for a spectrum that lies below another one. */
  mark3: [number, number, number];
  sand3: [number, number, number];
  positive: [number, number, number];
  negative: [number, number, number];
}

function read(): Colours {
  // The browser resolves light-dark() and variables only for a real property of a real element.
  const probe = document.createElement("span");
  // The area of the spectra may be light in a dark window, or the other way round.
  (document.querySelector(".view[data-appearance]") ?? document.body).append(probe);
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  const of = (name: string): [string, [number, number, number]] => {
    probe.style.color = `var(${name})`;
    const css = getComputedStyle(probe).color;
    if (!context) return [css, [0, 0, 0]];
    context.clearRect(0, 0, 1, 1);
    context.fillStyle = css;
    context.fillRect(0, 0, 1, 1);
    const [r = 0, g = 0, b = 0] = context.getImageData(0, 0, 1, 1).data;
    return [css, [r / 255, g / 255, b / 255]];
  };
  const [sea, positive] = of("--sea");
  const [sand, negative] = of("--sand");
  const [mark, mark3] = of("--mark");
  const [soft] = of("--ink-soft");
  const [rule] = of("--rule");
  probe.remove();
  return { sea, sand, mark, soft, rule, positive, negative, mark3, sand3: negative };
}

/** Changes with the appearance of the system or of the app. */
export function useColours(): Colours {
  const [colours, setColours] = useState(read);
  useEffect(() => {
    const again = () => setColours(read());
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    media.addEventListener("change", again);
    // The attribute is on the page only after this change was drawn.
    const later = () => requestAnimationFrame(again);
    const unsubscribe = usePreferences.subscribe((now, before) => {
      if (now.spectra_appearance !== before.spectra_appearance) later();
    });
    if (usePreferences.getState().spectra_appearance !== "same") later();
    const observer = new MutationObserver(again);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-appearance"] });
    return () => {
      media.removeEventListener("change", again);
      observer.disconnect();
      unsubscribe();
    };
  }, []);
  return colours;
}
