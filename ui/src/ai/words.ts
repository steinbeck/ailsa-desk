/** The last whole sentence of what it said: enough to know what is going on. */
export function lastWords(text: string): string {
  const line =
    text
      .replace(/[*_`#>]+/g, "")
      .trim()
      .split(/\n+/)
      .at(-1) ?? "";
  // A point inside a number ends no sentence: only one with a space behind it does.
  return line
    .split(/(?<=[.!?])\s+/)
    .slice(-2)
    .join(" ")
    .trim();
}
