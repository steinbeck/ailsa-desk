/** Whether the standing conclusion is about the entries as they are, or about earlier ones. The core compares them. */
import { useEffect, useState } from "react";
import { request } from "./client";
import { useProject } from "./project";

export function useChangedSince(conclusion: string | undefined): boolean {
  const step = useProject(s => s.steps.length);
  const opened = useProject(s => s.opened);
  const [changed, setChanged] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `step` and `opened` stand for the entries
  useEffect(() => {
    if (!conclusion) {
      setChanged(false);
      return;
    }
    let current = true;
    request<number | null>("conclusion.changed").then(
      since => current && setChanged(since !== null),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [conclusion, step, opened]);
  return changed;
}
