/** Drawing a conclusion: what it says, what it rests on, and what it has to admit. */
import { useEffect, useState } from "react";
import { Checkbox, Radio, RadioGroup } from "react-aria-components";
import { useCandidates } from "../core/candidates";
import { request, run } from "../core/client";
import { attempt, complain } from "../core/notice";
import { useAll, useIsPast, useProject } from "../core/project";
import { pickMany } from "../core/selection";
import { openDialog, useStage } from "../core/stage";
import type { Conclusion } from "../generated/Conclusion";
import type { ConclusionKind } from "../generated/ConclusionKind";
import type { Draft } from "../generated/Draft";
import type { Offered } from "../generated/Offered";
import { ppm, said, tr, useT } from "../i18n";
import { Button } from "../parts";
import { Choose } from "../parts/Choose";
import { Window } from "../parts/Window";

const KINDS: readonly ConclusionKind[] = ["proposal", "undecided", "nothing_fits", "not_enough_data"];

export function ConcludeWindow() {
  const t = useT();
  const open = useStage(s => s.dialog === "conclude");
  return (
    <Window name="conclude" title={t("conclude.title")} size="text">
      {open ? <ConcludeForm /> : null}
    </Window>
  );
}

/** Waits until the search made for the record is ranked. */
async function rankedRun(): Promise<boolean> {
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

function ConcludeForm() {
  const t = useT();
  const list = useCandidates(s => s.list);
  const wanted = useStage(s => s.page);
  const items = list?.items ?? [];
  const tied = items.filter(c => c.tied).length > 0;
  const [kind, setKind] = useState<ConclusionKind>(
    items.length === 0 ? "nothing_fits" : tied ? "undecided" : "proposal",
  );
  const [key, setKey] = useState<string>(wanted ?? items[0]?.key ?? "");
  const [draft, setDraft] = useState<Draft | null>(null);
  const [left, setLeft] = useState<ReadonlySet<string>>(new Set());
  const [own, setOwn] = useState("");
  const [busy, setBusy] = useState(false);
  const about = kind === "proposal" ? key : null;
  useEffect(() => {
    let current = true;
    void attempt(request<Draft>("conclusion.draft", { key: about })).then(d => {
      if (current && d) setDraft(d);
    });
    return () => {
      current = false;
    };
  }, [about]);

  const chosen = (offers: readonly Offered[]) =>
    offers.filter(o => o.needed || !left.has(o.text.en)).map(o => ({ text: said(o.text), refs: o.refs }));
  const declare = async () => {
    if (!draft) return;
    setBusy(true);
    let support = draft.support;
    let still = draft.open;
    if (kind === "proposal" && !draft.run) {
      if (!(await rankedRun())) {
        setBusy(false);
        complain(tr("conclude.noRanking"));
        return;
      }
      const fresh = await attempt(request<Draft>("conclusion.draft", { key: about }));
      support = fresh?.support ?? support;
      still = fresh?.open ?? still;
    }
    const words = own.trim() ? [{ text: own.trim(), refs: [] }] : [];
    const receipt = await attempt(
      run("conclusion.declare", {
        kind,
        key: about,
        support: [...words, ...(kind === "proposal" ? chosen(support) : [])],
        open: chosen(still),
      }),
    );
    setBusy(false);
    if (receipt) openDialog(null);
  };
  const toggle = (o: Offered, on: boolean) => {
    const next = new Set(left);
    if (on) next.delete(o.text.en);
    else next.add(o.text.en);
    setLeft(next);
  };
  return (
    <div className="conclude">
      <RadioGroup
        className="radios"
        value={kind}
        onChange={k => setKind(k as ConclusionKind)}
        aria-label={t("conclude.title")}
      >
        {KINDS.map(k => (
          <Radio key={k} value={k} className="radio" isDisabled={k === "proposal" && items.length === 0}>
            <span className="radio-dot" aria-hidden="true" />
            {t(`conclude.${k}`)}
          </Radio>
        ))}
      </RadioGroup>
      {kind === "proposal" && items.length > 0 ? (
        <Choose
          label={t("conclude.which")}
          value={key}
          onChange={setKey}
          options={items.slice(0, 12).map((c, i) => ({
            key: c.key,
            text: t("conclude.candidate", { n: i + 1, mean: c.mean === null ? "–" : ppm(c.mean, 1), smiles: c.smiles }),
          }))}
        />
      ) : null}
      {draft && kind === "proposal" ? (
        <Offers title={t("conclude.support")} offers={draft.support} left={left} toggle={toggle} />
      ) : null}
      {draft && draft.open.length > 0 ? (
        <>
          <Offers title={t("conclude.still")} offers={draft.open} left={left} toggle={toggle} />
          <p className="small soft">{t("conclude.needed")}</p>
        </>
      ) : null}
      <label className="conclude-own">
        <span className="small">{t("conclude.own")}</span>
        <textarea rows={3} value={own} onChange={e => setOwn(e.target.value)} />
      </label>
      <div className="conclude-end">
        <Button onPress={() => openDialog(null)}>{t("cancel")}</Button>
        <Button look="primary" isDisabled={!draft || busy} onPress={() => void declare()}>
          {t(busy ? "conclude.searching" : "conclude.declare")}
        </Button>
      </div>
    </div>
  );
}

function Offers({
  title,
  offers,
  left,
  toggle,
}: {
  title: string;
  offers: readonly Offered[];
  left: ReadonlySet<string>;
  toggle: (offered: Offered, on: boolean) => void;
}) {
  return (
    <fieldset className="offers">
      <legend>{title}</legend>
      {offers.map(o => (
        <Checkbox
          key={o.text.en}
          className="check"
          isSelected={o.needed || !left.has(o.text.en)}
          isDisabled={o.needed}
          onChange={on => toggle(o, on)}
        >
          <span className="check-box" aria-hidden="true" />
          <span>{said(o.text)}</span>
        </Checkbox>
      ))}
    </fieldset>
  );
}

/** The conclusion that holds at present. */
export function useConclusion(): Conclusion | undefined {
  return useAll("outcome")
    .filter(c => !c.withdrawn)
    .at(-1);
}

/** The conclusion in one or two lines, with a way back. The candidate it names is marked in the list. */
export function ConclusionNow() {
  const t = useT();
  const past = useIsPast();
  const now = useConclusion();
  const place = useCandidates(s => (now?.key ? (s.list?.items.findIndex(c => c.key === now.key) ?? -1) : -1));
  if (!now) return null;
  return (
    <div className="conclusion" data-kind={now.kind}>
      <p>
        <span className="small soft">{t(now.origin.from === "ai" ? "conclude.byAi" : "conclude.now")}</span>{" "}
        <strong>{place >= 0 ? t("conclude.place", { n: place + 1 }) : t(`conclude.${now.kind}`)}</strong>
      </p>
      <div className="conclusion-end">
        <Button look="quiet" small onPress={() => pickMany([...now.support, ...now.open].flatMap(s => s.refs))}>
          {t("doubts.show")}
        </Button>
        {past ? null : (
          <Button look="quiet" small onPress={() => void attempt(run("conclusion.withdraw", { conclusion: now.id }))}>
            {t("conclude.withdraw")}
          </Button>
        )}
      </div>
    </div>
  );
}
