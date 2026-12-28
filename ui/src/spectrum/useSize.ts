import { type RefObject, useEffect, useState } from "react";

/** Size of an element in CSS pixels, exact to the fraction, and the pixel ratio of the screen it is on. */
export function useSize(element: RefObject<Element | null>): { width: number; height: number; ratio: number } {
  const [size, setSize] = useState({ width: 0, height: 0, ratio: window.devicePixelRatio });
  useEffect(() => {
    const target = element.current;
    if (!target) return;
    const observer = new ResizeObserver(entries => {
      const box = entries[0]?.contentRect;
      if (box) setSize({ width: box.width, height: box.height, ratio: window.devicePixelRatio });
    });
    observer.observe(target);
    return () => observer.disconnect();
  }, [element]);
  return size;
}
