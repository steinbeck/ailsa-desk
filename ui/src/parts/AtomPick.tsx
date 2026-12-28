/** One or several atoms of the project by label and shift, in a list that opens. */
import { useState } from "react";
import { Dialog, DialogTrigger, ListBox, ListBoxItem, Popover } from "react-aria-components";
import { inOrder, useAll, useProject } from "../core/project";
import type { Atom } from "../generated/Atom";
import { ppm } from "../i18n";
import { Button } from ".";

export function AtomPick({
  label,
  empty,
  value,
  onChange,
  several = false,
  clearable = several,
  only = () => true,
}: {
  label: string;
  /** Shown as long as nothing is chosen. */
  empty: string;
  value: readonly string[];
  onChange: (value: string[]) => void;
  several?: boolean;
  /** May end up empty. */
  clearable?: boolean;
  /** Which atoms are offered. */
  only?: (atom: Atom) => boolean;
}) {
  const [open, setOpen] = useState(false);
  const atoms = inOrder(useAll("atom")).filter(only);
  const entities = useProject(s => s.entities);
  const names = value.map(id => {
    const atom = entities.get(id);
    return atom?.type === "atom" ? atom.label : id;
  });
  return (
    <DialogTrigger isOpen={open} onOpenChange={setOpen}>
      <Button className="atom-pick" aria-label={`${label}: ${names.join(", ") || empty}`}>
        <span className={names.length === 0 ? "soft" : "atom-pick-names"}>{names.join(", ") || empty}</span>
        <span aria-hidden="true" className="choose-arrow" />
      </Button>
      <Popover className="popover" offset={2} placement="bottom start">
        <Dialog className="dialog" aria-label={label}>
          <ListBox
            aria-label={label}
            className="menu atom-menu"
            autoFocus
            selectionMode={several ? "multiple" : "single"}
            // Esc closes the list and keeps what was chosen.
            escapeKeyBehavior="none"
            disallowEmptySelection={!clearable}
            selectedKeys={value}
            onSelectionChange={keys => {
              onChange([...keys].map(String));
              if (!several) setOpen(false);
            }}
          >
            {atoms.map(a => (
              <ListBoxItem key={a.id} id={a.id} className="menu-item" textValue={a.label}>
                <span>
                  {a.label}
                  {a.shift !== null ? <span className="soft"> {ppm(a.shift)}</span> : null}
                </span>
              </ListBoxItem>
            ))}
          </ListBox>
        </Dialog>
      </Popover>
    </DialogTrigger>
  );
}
