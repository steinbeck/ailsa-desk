/** Which article is open. Help stands beside the work and does not block it. */
import { act } from "../core/actionList";
import { useStage } from "../core/stage";
import { language } from "../i18n";
import { articleFor } from "./articles";

/** The part of the window somebody is at: where the focus is, else where the pointer rests, else the view. */
function placeNow(): string {
  // A window that lies over everything is the place, whatever is behind it.
  const { dialog } = useStage.getState();
  if (dialog && dialog !== "search") return dialog;
  const at = (e: Element | null | undefined) => e?.closest<HTMLElement>("[data-help]")?.dataset["help"];
  const focused = document.activeElement === document.body ? null : document.activeElement;
  return at(focused) ?? at([...document.querySelectorAll(":hover")].at(-1)) ?? "start";
}

let before: Element | null = null;

export function openHelp(name?: string): void {
  if (useStage.getState().help === null) before = document.activeElement;
  // An open window stays, with what was entered in it; help stands beside it. Only the search has done its work.
  const { dialog } = useStage.getState();
  useStage.setState({
    help: name ?? articleFor(language(), placeNow())?.name ?? "start",
    dialog: dialog === "search" ? null : dialog,
  });
  // The panel is not there yet when it opens for the first time.
  window.setTimeout(() => document.querySelector<HTMLElement>(".help h2")?.focus(), 30);
}

export function closeHelp(): void {
  useStage.setState({ help: null });
  if (before instanceof HTMLElement && before.isConnected) before.focus();
}

/** Links in articles: another article, an action of the app (`action:tour.start`), or a page on the web. */
export function followHelp(to: string, external: (url: string) => void): void {
  if (to.startsWith("https://")) {
    external(to);
    return;
  }
  if (to.startsWith("action:")) {
    act(to.slice(7));
    return;
  }
  const [file = "", id] = to.split("#");
  if (file) useStage.setState({ help: file.replace(/\.md$/, "") });
  window.setTimeout(() => {
    document.querySelector(".help-body")?.scrollTo(0, 0);
    // The link that was followed is gone with its article; go on reading from the new title.
    document.querySelector<HTMLElement>(".help h2")?.focus();
    if (id) document.getElementById(`help-${id}`)?.scrollIntoView({ block: "start" });
  }, 30);
}
