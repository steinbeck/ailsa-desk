/**
 * Moments that matter for the speed of the app, readable from outside (`performance.getEntriesByName`). The end-to-end flow
 * `06-speed` measures with them. Each is kept only once, so nothing piles up.
 */
export function moment(name: string): void {
  performance.clearMarks(name);
  performance.mark(name);
}
