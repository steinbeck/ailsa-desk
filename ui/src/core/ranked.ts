/** The search that follows every change is not kept. What is said about a candidate refers to one that is. */
import { run } from "./client";
import { attempt } from "./notice";
import { useProject } from "./project";

/** Searches for the record and waits until the result is ranked. */
export async function rankedRun(): Promise<boolean> {
  const receipt = await attempt(run("search.start", { long_range: null }));
  const id = receipt?.created[0];
  if (!id) return false;
  return new Promise(resolve => {
    const look = () => {
      const { entities, jobs } = useProject.getState();
      const ranked = [...entities.values()].some(e => e.type === "ranking" && e.run === id);
      const busy = [...jobs.values()].some(j => j.about === id);
      const entity = entities.get(id);
      if (!ranked && (busy || (entity?.type === "run" && entity.state === "running"))) return;
      stop();
      resolve(ranked);
    };
    const stop = useProject.subscribe(look);
    look();
  });
}
