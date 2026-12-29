/** How a search is going: the time used, the time allowed, and what was found so far. The core counts, not the window. */
import { useProject } from "../core/project";
import type { Elapsed } from "../generated/Elapsed";
import type { Text } from "../generated/Text";
import { said, useT } from "../i18n";

export function Going({ time, text }: { time: Elapsed | null; text: Text | null }) {
  const t = useT();
  // Most searches are over before anybody could read it.
  if (!time || time.seconds < 1) return null;
  const words = t("search.going", { s: Math.floor(time.seconds), limit: Math.round(time.limit) });
  // It changes every second; read out each time, it would drown everything else.
  return (
    <span className="going small soft" aria-live="off">
      {text ? `${words}, ${said(text)}` : words}
    </span>
  );
}

/** The same for a search that was started, by its run, or for whichever is going on. */
export function RunGoing({ run }: { run?: string }) {
  const job = useProject(s =>
    [...s.jobs.values()].find(j => j.kind === "search" && (run === undefined || j.about === run)),
  );
  return job?.state.is === "running" ? <Going time={job.state.time} text={job.state.text} /> : null;
}
