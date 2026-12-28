/** Files and folders handed to the app from outside: double click, "Open with", dropped on its icon, command line. */
import { statSync } from "node:fs";
import { resolve } from "node:path";

/** The paths on a command line: whatever is not a switch and exists. The first word is the program itself. */
export function pathsIn(words: readonly string[], folder: string): string[] {
  return words
    .slice(1)
    .filter(w => w !== "" && w !== "." && !w.startsWith("-"))
    .map(w => resolve(folder, w))
    .filter(path => statSync(path, { throwIfNoEntry: false }) !== undefined);
}

/** Collects what arrives until the page can take it. Several files opened together come one by one on the Mac. */
export class Arrivals {
  private waiting: string[] = [];
  private taker: ((paths: string[]) => void) | null = null;
  private timer: NodeJS.Timeout | undefined;

  add(paths: readonly string[]): void {
    if (paths.length === 0) return;
    this.waiting.push(...paths);
    this.plan();
  }

  /** From now on they go here; `null` while the page is away. */
  give(taker: ((paths: string[]) => void) | null): void {
    this.taker = taker;
    this.plan();
  }

  private plan(): void {
    clearTimeout(this.timer);
    if (!this.taker || this.waiting.length === 0) return;
    this.timer = setTimeout(() => {
      const paths = this.waiting;
      this.waiting = [];
      this.taker?.(paths);
    }, 80);
  }
}
