/** The search that follows every change is not kept. What is said about a candidate refers to one that is. */
import { run } from "./client";
import { attempt } from "./notice";
import { useProject } from "./project";

/** Searches for the record and waits until the result is ranked. */
export const rankedRun = async (): Promise<boolean> => (await recordedRun())?.ranked ?? false;

/** The same for what is said about no candidate: the search, and whether there was anything to rank. */
export async function recordedRun(): Promise<{ id: string; ranked: boolean } | null> {
  const receipt = await attempt(run("search.start", { long_range: null }));
  const id = receipt?.created[0];
  if (!id) return null;
  return new Promise(resolve => {
    const look = () => {
      const { entities, jobs } = useProject.getState();
      const ranked = [...entities.values()].some(e => e.type === "ranking" && e.run === id);
      const busy = [...jobs.values()].some(j => j.about === id);
      const entity = entities.get(id);
      if (!ranked && (busy || (entity?.type === "run" && entity.state === "running"))) return;
      stop();
      resolve({ id, ranked });
    };
    const stop = useProject.subscribe(look);
    look();
  });
}
