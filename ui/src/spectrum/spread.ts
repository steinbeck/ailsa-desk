/** Moves positions apart until none are closer than `gap`, keeping their order and staying near where they belong. */
export function spread(positions: readonly number[], gap: number, length: number): number[] {
  const groups: { sum: number; count: number }[] = [];
  for (const p of positions) {
    groups.push({ sum: p, count: 1 });
    for (;;) {
      const [b, a] = [groups.at(-1), groups.at(-2)];
      if (!a || !b) break;
      const endOfA = a.sum / a.count + ((a.count - 1) * gap) / 2;
      const startOfB = b.sum / b.count - ((b.count - 1) * gap) / 2;
      if (startOfB - endOfA >= gap) break;
      groups.splice(-2, 2, { sum: a.sum + b.sum, count: a.count + b.count });
    }
  }
  const places = groups.flatMap(g => {
    const start = g.sum / g.count - ((g.count - 1) * gap) / 2;
    return Array.from({ length: g.count }, (_, i) => start + i * gap);
  });
  // Pushed back from both edges, each keeps its distance to the next.
  const last = places.length - 1;
  for (let i = last; i >= 0; i--) {
    places[i] = Math.min(places[i] as number, i === last ? length - 6 : (places[i + 1] as number) - gap);
  }
  for (let i = 0; i <= last; i++)
    places[i] = Math.max(places[i] as number, i === 0 ? 6 : (places[i - 1] as number) + gap);
  return places;
}
