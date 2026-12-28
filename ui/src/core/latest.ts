/**
 * For questions asked anew with every movement of the pointer: one at a time, and always the newest next. What was asked in
 * between is dropped, so the picture never lags behind a queue.
 */
export function latest<A, R>(
  ask: (argument: A) => Promise<R>,
  take: (result: R, argument: A) => void,
  fail: (error: unknown) => void = () => {},
): { (argument: A): void; drop(): void } {
  let busy = false;
  let next: { argument: A } | null = null;
  let round = 0;
  const go = (argument: A) => {
    busy = true;
    const mine = round;
    ask(argument)
      .then(
        result => mine === round && take(result, argument),
        error => mine === round && fail(error),
      )
      .finally(() => {
        busy = false;
        if (next) {
          const { argument: newest } = next;
          next = null;
          go(newest);
        }
      });
  };
  const call = (argument: A) => {
    if (busy) next = { argument };
    else go(argument);
  };
  /** Forgets what is under way: its answer no longer matters. */
  call.drop = () => {
    round++;
    next = null;
  };
  return call;
}
