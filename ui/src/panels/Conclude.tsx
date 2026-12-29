/** Drawing a conclusion: what it says, what it rests on, and what it has to admit. */
import { useEffect, useState } from "react";
import { Checkbox, Radio, RadioGroup } from "react-aria-components";
import { Reviews, useVerdict } from "../ai/Reviews";
import { nameOf, useCandidates } from "../core/candidates";
import { request, run } from "../core/client";
import { useChangedSince } from "../core/concluded";
import { attempt, complain } from "../core/notice";
import { useAll, useIsPast, useProject } from "../core/project";
import { recordedRun } from "../core/ranked";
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

function ConcludeForm() {
  const t = useT();
  const list = useCandidates(s => s.list);
  const wanted = useStage(s => s.page);
  const items = list?.items ?? [];
  const tied = items.filter(c => c.tied).length > 0;
  const live = useProject(s => s.live?.state);
  // That nothing was found says that nothing fits only if everything was looked at.
  const none = live?.is === "done" && live.outcome === "no_solution" ? "nothing_fits" : "not_enough_data";
  const [kind, setKind] = useState<ConclusionKind>(items.length === 0 ? none : tied ? "undecided" : "proposal");
  const [key, setKey] = useState<string>(wanted ?? (items[0] ? nameOf(items[0]) : ""));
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
    // The search the sentences come from is the one the conclusion rests on.
    let search = draft.run;
    // Whatever is said, it is said about a search of the present entries. Only that the data do not suffice may stand without one,
    // where nothing can be searched yet.
    const searchable = live?.is !== "idle" && live?.is !== "unlike";
    if (!draft.run && (kind !== "not_enough_data" || searchable)) {
      const made = await recordedRun();
      if (!made || (kind === "proposal" && !made.ranked)) {
        setBusy(false);
        if (made) complain(tr("conclude.noRanking"));
        return;
      }
      const fresh = await attempt(request<Draft>("conclusion.draft", { key: about }));
      support = fresh?.support ?? support;
      still = fresh?.open ?? still;
      search = fresh?.run ?? null;
    }
    const words = own.trim() ? [{ text: own.trim(), refs: [] }] : [];
    const receipt = await attempt(
      run("conclusion.declare", {
        kind,
        key: about,
        support: [...words, ...(kind === "proposal" ? chosen(support) : [])],
        open: chosen(still),
        run: search,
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
            key: nameOf(c),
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
  const place = useCandidates(s => s.list?.items.findIndex(c => c.key === now?.key && c.smiles === now.smiles) ?? -1);
  const refuted = useVerdict(now) === "refuted";
  const changed = useChangedSince(now?.id) && !past;
  if (!now) return null;
  // That it fits best was true of other entries. Which one it was says the report, with its drawing.
  const before = changed && now.kind === "proposal" ? t("conclude.then") : t(`conclude.${now.kind}`);
  const what = place >= 0 ? t("conclude.place", { n: place + 1 }) : before;
  return (
    <div className="conclusion" data-kind={now.kind} data-refuted={refuted || undefined}>
      <p>
        <span className="small soft">{t(now.origin.from === "ai" ? "conclude.byAi" : "conclude.now")}</span>{" "}
        {refuted ? (
          <>
            <strong className="alarm">{t("conclude.refuted")}</strong> <s>{what}</s>
          </>
        ) : (
          <strong>{what}</strong>
        )}
      </p>
      {changed ? <p className="small attention">{t("conclude.changed")}</p> : null}
      <Reviews of={now} brief />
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
