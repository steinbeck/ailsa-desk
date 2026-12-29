/** What is known about the chosen correlations and what can be made of them, with a reason for whoever wants to give one. */
import { useState } from "react";
import { keyHint } from "../core/actionList";
import { run } from "../core/client";
import { endsOf, grounds, judge } from "../core/links";
import { attempt } from "../core/notice";
import { useIsPast, useProject } from "../core/project";
import type { Link } from "../generated/Link";
import type { LinkStatus } from "../generated/LinkStatus";
import { ppm, tr, useT } from "../i18n";
import { isAmbiguous } from "../panels/Atoms";
import { Button } from "../parts";

export function usualReach(link: Link): boolean {
  return link.reach === null || link.reach[1] <= 3;
}

export function describeLink(link: Link): string {
  const status = tr(`links.${link.status}`);
  const further = usualReach(link) || !link.reach ? "" : `, ${tr("links.further", { n: link.reach[1] })}`;
  return `${status}${further}${isAmbiguous(link) ? `, ${tr("links.either")}` : ""}`;
}

/** The kind of line tells how certain a link is. */
export function LinkMark({ link, cosy, own = false }: { link: Link | null; cosy?: Link | null; own?: boolean }) {
  return (
    <svg viewBox="0 0 24 24" className="mark" aria-hidden="true">
      {own ? <path d="M3 21 L21 3" className="mark-own" /> : null}
      {cosy ? <path d="M4 21 H20" className="mark-cosy" data-status={cosy.status} /> : null}
      {cosy?.status === "rejected" ? <path d="M8 23.5 L16 17.5" className="mark-strike" /> : null}
      {link ? (
        <g
          data-status={link.status}
          data-far={!usualReach(link) || undefined}
          data-either={isAmbiguous(link) || undefined}
        >
          <rect x="5.5" y="3.5" width="13" height="13" rx="6.5" className="mark-hmbc" />
          {isAmbiguous(link) && link.status === "used" ? <circle cx="12" cy="10" r="3" className="mark-core" /> : null}
          {link.status === "rejected" ? <path d="M5 17 L19 3" className="mark-strike" /> : null}
        </g>
      ) : null}
    </svg>
  );
}

const STATES = [
  ["used", "links.use"],
  ["held", "links.hold"],
  ["rejected", "links.reject"],
] as const;

export function LinkBar({ links, done }: { links: readonly Link[]; done?: () => void }) {
  const past = useIsPast();
  const [first] = links;
  if (!first) return null;
  return (
    <div className="link-bar" role="toolbar" aria-label={tr("links.chosen")}>
      {links.length === 1 ? <About link={first} /> : <strong>{tr("links.many", { n: links.length })}</strong>}
      {past ? null : <Judge key={links.map(l => l.id).join()} links={links} {...(done ? { done } : {})} />}
    </div>
  );
}

function About({ link }: { link: Link }) {
  const t = useT();
  const entities = useProject(s => s.entities);
  const peak = link.peak ? entities.get(link.peak) : undefined;
  const { reason, measured } = grounds(link);
  return (
    <div className="link-about">
      <LinkMark link={link} />
      <strong>
        {t(`kind.${link.kind}`)}
        {peak?.type === "peak" ? ` ${peak.at.map(v => ppm(v)).join(" / ")}` : ""}
      </strong>
      <span>{endsOf(link, entities)}</span>
      <span>{describeLink(link)}</span>
      {reason ? <span>{t("links.because", { reason })}</span> : null}
      {measured ? <span className="soft small">{t("links.measured", { what: measured })}</span> : null}
    </div>
  );
}

function Judge({ links, done }: { links: readonly Link[]; done?: () => void }) {
  const t = useT();
  const [why, setWhy] = useState("");
  const [first] = links as [Link, ...Link[]];
  const give = async (status: LinkStatus | null) => {
    if (!(await judge(links, status, why))) return;
    setWhy("");
    done?.();
  };
  const oneKind = links.every(l => l.kind === first.kind);
  // The next bond beyond what is usual: HMBC reaches two or three, COSY three.
  const least = first.kind === "cosy" ? 3 : 2;
  const usual = links.every(usualReach);
  return (
    <form
      className="link-actions"
      onSubmit={e => {
        e.preventDefault();
        if (why.trim()) void give(null);
      }}
    >
      <input
        className="field link-why"
        value={why}
        onChange={e => setWhy(e.target.value)}
        aria-label={t("links.why")}
        placeholder={t("links.why")}
      />
      {why.trim() ? (
        <Button small type="submit">
          {t("links.onlyWhy")}
        </Button>
      ) : null}
      {STATES.map(([status, name]) => (
        <Button
          key={status}
          small
          isDisabled={!why.trim() && links.every(l => l.status === status)}
          hint={keyHint(`link.${status}`)}
          onPress={() => void give(status)}
        >
          {t(name)}
        </Button>
      ))}
      {oneKind && first.kind !== "one_bond" ? (
        <Button
          small
          onPress={() => {
            const reach: [number, number] = [least, usual ? 4 : 3];
            void attempt(
              run("links.set", { links: links.map(l => l.id), status: "used", reach }, why.trim() || undefined),
            );
            setWhy("");
          }}
        >
          {usual ? t("links.reachFour") : t("links.reachUsual")}
        </Button>
      ) : null}
    </form>
  );
}

export function Legend() {
  const t = useT();
  const sample = (status: LinkStatus, reach: [number, number] | null = null): Link => ({
    id: status,
    kind: "hmbc",
    peak: null,
    a: [],
    b: [],
    status,
    reach,
    basis: { en: "", de: "" },
    origin: { from: "human" },
  });
  return (
    <div className="link-bar small soft">
      <div className="link-about">
        {STATES.map(([s]) => (
          <span key={s} className="legend">
            <LinkMark link={sample(s)} /> {t(`links.${s}`)}
          </span>
        ))}
        <span className="legend">
          <LinkMark link={sample("used", [2, 4])} /> {t("links.further", { n: 4 })}
        </span>
        <span className="legend">
          <LinkMark link={{ ...sample("used"), a: ["1", "2"] }} /> {t("links.either")}
        </span>
        <span className="legend">
          <LinkMark link={null} own /> HSQC
        </span>
        <span className="legend">
          <LinkMark link={null} cosy={sample("used")} /> COSY
        </span>
      </div>
    </div>
  );
}
