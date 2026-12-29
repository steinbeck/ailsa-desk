/** Fragments every structure must or must not contain: the list, and a place to make one from a block, a text or a drawing. */
import { type FormEvent, useEffect, useMemo, useState } from "react";
import {
  Autocomplete,
  Dialog,
  DialogTrigger,
  Header,
  Input,
  Label,
  Menu,
  MenuItem,
  MenuSection,
  Popover,
  TextField,
} from "react-aria-components";
import { Refused, request, run } from "../core/client";
import { prettyFormula } from "../core/formula";
import { attempt } from "../core/notice";
import { useAll } from "../core/project";
import type { Block } from "../generated/Block";
import type { Command } from "../generated/Command";
import type { Fragment } from "../generated/Fragment";
import type { FragmentUse } from "../generated/FragmentUse";
import type { Sketch } from "../generated/Sketch";
import { said, useT } from "../i18n";
import { Editor } from "../molecule/Editor";
import { type Drawn, overfull, pieces } from "../molecule/edits";
import { FragmentPicture } from "../molecule/Fragment";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { NO_DRAFT, useDraft } from "./data";
import { Basis, Carries, RemoveButton, Trial, Why } from "./parts";

const USES: readonly FragmentUse[] = ["required", "forbidden", "off"];

export function FragmentsPage() {
  return (
    <>
      <List />
      <Composer />
    </>
  );
}

function List() {
  const t = useT();
  const fragments = useAll("fragment");
  const changed = useDraft(s => s.of);
  return (
    <section aria-labelledby="given-fragments">
      <h3 id="given-fragments">{t("fragments.title")}</h3>
      {fragments.length === 0 ? <p className="soft small">{t("fragments.none")}</p> : null}
      <ul className="condition-list fragment-list">
        {fragments.map(f => (
          <li key={f.id} data-off={f.mode === "off" || undefined} data-chosen={changed === f.id || undefined}>
            <FragmentPicture value={f} label={t("fragments.picture", { name: f.name })} />
            <span className="condition-text">
              {f.name}
              <Basis basis={f.basis} origin={f.origin} />
            </span>
            {f.mode === "off" ? <span /> : <Carries id={f.id} />}
            <Choose
              label={t("fragments.useOf", { name: f.name })}
              hideLabel
              value={f.mode}
              options={USES.map(key => ({ key, text: t(`fragments.${key}`) }))}
              onChange={mode => void attempt(run("fragments.set", { fragment: f.id, mode, ...KEEP }))}
            />
            <Button look="quiet" small onPress={() => useDraft.setState(draftOf(f))}>
              {t("fragments.change")}
            </Button>
            <RemoveButton
              what={f.name}
              onPress={() => {
                if (changed === f.id) useDraft.setState(NO_DRAFT);
                void attempt(run("fragments.remove", { fragments: [f.id] }));
              }}
            />
          </li>
        ))}
      </ul>
    </section>
  );
}

const reasonOf = (error: unknown) => (error instanceof Refused ? said(error.text) : String(error));
const KEEP = { name: null, atoms: null, bonds: null };

function draftOf(f: Fragment) {
  return {
    drawing: { atoms: f.atoms, bonds: f.bonds },
    name: f.name,
    mode: f.mode === "off" ? ("required" as const) : f.mode,
    why: said(f.basis),
    of: f.id,
  };
}

/** Something to call a fragment that was only drawn: C₄O. */
function composition({ atoms }: Drawn): string {
  const counts = new Map<string, number>();
  for (const { element } of atoms) counts.set(element, (counts.get(element) ?? 0) + 1);
  const order = [...counts.keys()].sort((a, b) => Number(b === "C") - Number(a === "C") || a.localeCompare(b));
  return prettyFormula(order.map(e => `${e}${(counts.get(e) ?? 1) > 1 ? counts.get(e) : ""}`).join(""));
}

function Composer() {
  const t = useT();
  const { drawing, name, mode, why, of } = useDraft();
  const set = useDraft.setState;
  const [remark, setRemark] = useState<{ text: string; bad: boolean } | null>(null);
  const ready =
    drawing.atoms.length > 0 && pieces(drawing) === 1 && !drawing.atoms.some((_, i) => overfull(drawing, i));
  const title = name.trim() || composition(drawing);
  const parts = { name: title, atoms: [...drawing.atoms], bonds: [...drawing.bonds] };
  const command: Command | null = !ready
    ? null
    : of
      ? { cmd: "fragments.set", args: { fragment: of, mode, ...parts } }
      : { cmd: "fragments.add", args: { mode, ...parts } };
  const take = (sketch: Sketch, called: string) => {
    set({ drawing: { atoms: sketch.atoms, bonds: sketch.bonds }, name: called });
    const left = sketch.ignored.map(said).join(", ");
    const words = [left ? t("fragments.ignored", { what: left }) : "", sketch.rewritten ? said(sketch.rewritten) : ""];
    const text = words.filter(Boolean).join(" ");
    setRemark(text ? { text, bad: false } : null);
  };
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!command) return;
    try {
      await run(command.cmd, command.args, why || undefined);
      set({ ...NO_DRAFT, mode });
      setRemark(null);
    } catch (error) {
      setRemark({ text: reasonOf(error), bad: true });
    }
  };
  return (
    <section aria-labelledby="new-fragment" className="composer">
      <h3 id="new-fragment">{of ? t("fragments.changing", { name: title }) : t("fragments.new")}</h3>
      <div className="fragment-sources">
        <BlockPick onTake={take} />
        <TextInput onTake={take} onRefused={text => setRemark({ text, bad: true })} />
        {remark ? (
          <p className={`small ${remark.bad ? "attention" : "soft"}`} aria-live="polite">
            {remark.text}
          </p>
        ) : null}
      </div>
      <Editor label={t("fragments.drawing")} value={drawing} onChange={next => set({ drawing: next })} />
      <form className="fragment-entry" onSubmit={submit}>
        <TextField className="why" value={name} onChange={value => set({ name: value })}>
          <Label>{t("fragments.name")}</Label>
          <Input className="field" placeholder={composition(drawing)} />
        </TextField>
        <Choose
          label={t("fragments.use")}
          value={mode}
          options={(["required", "forbidden"] as const).map(key => ({ key, text: t(`fragments.${key}`) }))}
          onChange={value => set({ mode: value })}
        />
        <Why value={why} onChange={value => set({ why: value })} />
        <div className="fragment-buttons">
          <Button type="submit" isDisabled={!ready}>
            {t(of ? "fragments.save" : "fragments.add")}
          </Button>
          {of ? (
            <Button look="quiet" onPress={() => set(NO_DRAFT)}>
              {t("input.cancel")}
            </Button>
          ) : null}
        </div>
        <Trial command={command} />
      </form>
    </section>
  );
}

function BlockPick({ onTake }: { onTake: (sketch: Sketch, name: string) => void }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  return (
    <div className="block-pick">
      <span className="choose-name" aria-hidden="true">
        {t("fragments.block")}
      </span>
      <DialogTrigger isOpen={open} onOpenChange={setOpen}>
        <Button className="choose-button" aria-label={`${t("fragments.block")}: ${t("fragments.blockHint")}`}>
          <span className="soft">{t("fragments.blockHint")}</span>
          <span aria-hidden="true" className="choose-arrow" />
        </Button>
        <Popover className="popover" offset={2} placement="bottom start">
          <Dialog className="dialog" aria-label={t("fragments.block")}>
            <Blocks
              onChoose={key => {
                setOpen(false);
                void attempt(request<Sketch>("fragments.block", { key })).then(s => s && onTake(s, said(s.name)));
              }}
            />
          </Dialog>
        </Popover>
      </DialogTrigger>
    </div>
  );
}

function Blocks({ onChoose }: { onChoose: (key: string) => void }) {
  const t = useT();
  const [blocks, setBlocks] = useState<readonly Block[]>([]);
  const atoms = useAll("atom");
  const [typed, setTyped] = useState("");
  useEffect(() => {
    void request<Block[]>("fragments.blocks").then(setBlocks, () => {});
  }, []);
  const groups = useMemo(() => {
    const there = new Set(atoms.map(a => a.element));
    const wanted = typed.trim().toLowerCase();
    const found = new Map<string, Block[]>();
    for (const block of blocks) {
      // What the formula has no atoms for is of no use, neither required nor forbidden.
      if (there.size > 0 && block.elements.some(e => !there.has(e))) continue;
      const group = said(block.group);
      if (!`${said(block.name)} ${block.name.en} ${group}`.toLowerCase().includes(wanted)) continue;
      found.set(group, [...(found.get(group) ?? []), block]);
    }
    return [...found];
  }, [blocks, atoms, typed]);
  return (
    <Autocomplete inputValue={typed} onInputChange={setTyped} filter={() => true}>
      <TextField autoFocus aria-label={t("fragments.blockName")} className="block-search">
        <Input className="field" placeholder={t("fragments.blockName")} />
      </TextField>
      <Menu
        aria-label={t("fragments.block")}
        className="menu block-menu"
        renderEmptyState={() => <p className="soft small block-none">{t("fragments.noBlock")}</p>}
        onAction={key => onChoose(String(key))}
      >
        {groups.map(([group, list]) => (
          <MenuSection key={group}>
            <Header className="menu-title">{group}</Header>
            {list.map(b => (
              <MenuItem key={b.key} id={b.key} className="menu-item" textValue={said(b.name)}>
                {said(b.name)}
              </MenuItem>
            ))}
          </MenuSection>
        ))}
      </Menu>
    </Autocomplete>
  );
}

function TextInput({
  onTake,
  onRefused,
}: {
  onTake: (sketch: Sketch, name: string) => void;
  onRefused: (why: string) => void;
}) {
  const t = useT();
  const [text, setText] = useState("");
  return (
    <form
      className="fragment-text"
      onSubmit={e => {
        e.preventDefault();
        request<Sketch>("fragments.read", { text }).then(
          sketch => {
            onTake(sketch, text.trim());
            setText("");
          },
          error => onRefused(reasonOf(error)),
        );
      }}
    >
      <TextField value={text} onChange={setText}>
        <Label className="choose-name">{t("fragments.text")}</Label>
        <Input className="field" placeholder={t("fragments.textHint")} spellCheck="false" autoComplete="off" />
      </TextField>
      <Button type="submit" isDisabled={text.trim() === ""}>
        {t("fragments.read")}
      </Button>
    </form>
  );
}
