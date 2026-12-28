/** The way to the window for known compounds. It works with and without a project. */
import { provideActions } from "../core/actionList";
import { openDialog } from "../core/stage";
import { tr } from "../i18n";

export function openLookup(): void {
  openDialog("lookup");
}

// In a menu of its own: looking up is no step of the elucidation.
provideActions([
  {
    id: "lookup.open",
    name: () => tr("lookup.open"),
    group: "tools",
    also: [
      "dereplication",
      "Dereplikation",
      "database",
      "Datenbank",
      "COCONUT",
      "nmrshiftdb",
      "natural products",
      "Naturstoffe",
    ],
    act: openLookup,
  },
]);
