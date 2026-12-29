/** Finding by words: small differences in spelling do not matter, the beginning of a word counts more than its middle. */

export function plain(text: string): string {
  return text
    .toLowerCase()
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .replace(/ß/g, "ss")
    .replace(/[₀-₉]/g, c => String(c.charCodeAt(0) - 0x2080))
    .replace(/¹³/g, "13")
    .replace(/¹/g, "1");
}

/** 0: does not occur. The first of the texts is the name and counts most. */
export function score(query: string, texts: readonly string[]): number {
  const asked = plain(query).trim();
  if (!asked) return 1;
  const all = texts.map(plain);
  let sum = 0;
  for (const word of asked.split(/\s+/)) {
    let best = 0;
    all.forEach((text, i) => {
      const at = text.indexOf(word);
      if (at < 0) return;
      const start = at === 0 || !/[\p{L}\d]/u.test(text[at - 1] ?? "");
      best = Math.max(best, (start ? 4 : 1) * (i === 0 ? 2 : 1) + (text === asked ? 8 : 0));
    });
    if (best === 0) return 0;
    sum += best;
  }
  return sum;
}

/** Without the items that want to be asked for by words of their own, unless one of these stands there, or its first three letters. */
export function meant<T extends { only?: readonly string[] | undefined }>(query: string, items: readonly T[]): T[] {
  const asked = plain(query)
    .split(/\s+/)
    .filter(word => word.length > 2);
  return items.filter(({ only }) => !only || only.some(word => asked.some(a => plain(word).startsWith(a))));
}

/** The items that contain every word asked for, best first; without a question all in their order. */
export function rank<T>(query: string, items: readonly T[], texts: (item: T) => readonly string[]): T[] {
  return items
    .map((item, i) => ({ item, i, s: score(query, texts(item)) }))
    .filter(x => x.s > 0)
    .sort((a, b) => b.s - a.s || a.i - b.i)
    .map(x => x.item);
}
