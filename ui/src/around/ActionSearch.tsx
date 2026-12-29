/** Finds every action by its name, also by the names other programs use, and carries it out. */
import { useMemo, useState } from "react";
import {
  Autocomplete,
  Dialog,
  Input,
  Label,
  Menu,
  MenuItem,
  Modal,
  ModalOverlay,
  SearchField,
} from "react-aria-components";
import { act, allActions, keysOf } from "../core/actionList";
import { keyLabel } from "../core/keys";
import { openDialog, useStage } from "../core/stage";
import { tr, useT } from "../i18n";
import { meant, rank } from "./findText";

export function ActionSearch() {
  const t = useT();
  const open = useStage(s => s.dialog === "search");
  return (
    <ModalOverlay className="veil veil-top" isOpen={open} onOpenChange={o => o || openDialog(null)} isDismissable>
      <Modal className="popover search-window">
        <Dialog className="dialog" aria-label={t("search.title")}>
          {/* Once is enough: usually the first Esc only empties a field. */}
          <div
            className="search-inside"
            onKeyDownCapture={e => {
              if (e.key !== "Escape") return;
              e.stopPropagation();
              openDialog(null);
            }}
          >
            <Search />
          </div>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}

function Search() {
  const t = useT();
  const [text, setText] = useState("");
  const all = useMemo(
    () =>
      allActions()
        .filter(a => a.id !== "actions.search")
        .map(action => ({ id: action.id, action, only: action.only, can: action.can?.() ?? true })),
    [],
  );
  const found = useMemo(() => {
    const sorted = rank(text, meant(text, all), ({ action: a }) => [
      a.name(),
      tr(`menu.${a.group}`),
      ...(a.also ?? []),
    ]);
    // What cannot be done now stays visible, but below.
    return [...sorted.filter(f => f.can), ...sorted.filter(f => !f.can)];
  }, [text, all]);
  return (
    <Autocomplete inputValue={text} onInputChange={setText} filter={() => true}>
      <SearchField autoFocus className="search-field">
        <Label className="visually-hidden">{t("search.field")}</Label>
        <Input className="search-input" placeholder={t("search.field")} />
      </SearchField>
      <Menu
        aria-label={t("search.title")}
        className="scroll found"
        items={found}
        disabledKeys={found.filter(f => !f.can).map(f => f.id)}
        renderEmptyState={() => <p className="empty soft">{t("search.none")}</p>}
        onAction={id => {
          // First close: the action may open a dialog or move the focus itself.
          openDialog(null);
          window.setTimeout(() => act(String(id)), 0);
        }}
      >
        {({ action, can }) => (
          <MenuItem id={action.id} className="found-item" textValue={action.name()}>
            <span className="found-name">{action.name()}</span>
            <span className="soft small">{can ? (action.on?.() ? t("search.isOn") : "") : t("search.notNow")}</span>
            <kbd>{keysOf(action) ? keyLabel(keysOf(action)) : ""}</kbd>
          </MenuItem>
        )}
      </Menu>
    </Autocomplete>
  );
}
