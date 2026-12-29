/**
 * What there is to say about the file of the project and about what did not work. It has lines of its own below the bar: a
 * sentence with two names of files in it would push everything else out of the bar.
 */
import type { ReactNode } from "react";
import { create } from "zustand";
import { saveAs, saveOverProtection } from "../core/actions";
import { dismiss, useNotice } from "../core/notice";
import { useProject } from "../core/project";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";

/** Sentences about the file that were read and put aside. Another one is shown, and these do not come back after it. */
const useAside = create<{ read: ReadonlySet<string> }>(() => ({ read: new Set() }));

function putAside(text: string, away: boolean): void {
  useAside.setState(({ read }) => ({ read: new Set(away ? [...read, text] : [...read].filter(r => r !== text)) }));
}

function useFileProblem(): string | null {
  // The language may change while it stands there.
  useT();
  const problem = useProject(s => s.saved?.problem ?? null);
  return problem ? said(problem) : null;
}

/** Whether the file is up to date, beside its name; with a problem also the way to the sentence about it. */
export function SaveWord() {
  const t = useT();
  const upToDate = useProject(s => s.saved?.up_to_date ?? true);
  const problem = useFileProblem();
  const read = useAside(s => s.read);
  const word = t(upToDate ? "save.done" : problem ? "save.failed" : "save.pending");
  if (!problem) return <span className="save-word">{word}</span>;
  const open = !read.has(problem);
  return (
    <Button
      look="quiet"
      small
      className="save-word"
      aria-expanded={open}
      hint={open ? undefined : problem}
      onPress={() => putAside(problem, open)}
    >
      {word}
    </Button>
  );
}

/** What was saved of a damaged file and what was not, as long as the project has no name of its own; then it is in the record. */
function useDamage(): string | null {
  useT();
  const damage = useProject(s => s.damage);
  return damage ? said(damage) : null;
}

/** Brings the sentence about the damage back after it was put aside. */
export function DamageSign() {
  const t = useT();
  const damage = useDamage();
  const read = useAside(s => s.read);
  if (!damage || !read.has(damage)) return null;
  return (
    <Button
      look="quiet"
      small
      className="attention"
      aria-label={t("save.damaged")}
      hint={damage}
      onPress={() => putAside(damage, false)}
    >
      <Icon name="warning" />
    </Button>
  );
}

export function Messages() {
  const t = useT();
  const failed = useProject(s => s.saved?.up_to_date === false);
  const isProtected = useProject(s => s.saved?.protected ?? false);
  const { text, news } = useNotice();
  const problem = useFileProblem();
  const damage = useDamage();
  const read = useAside(s => s.read);
  return (
    <>
      {damage && !read.has(damage) ? (
        <Line text={damage} role="alert" close={() => putAside(damage, true)}>
          <Button small onPress={() => void saveAs()}>
            {t("save.as")}
          </Button>
        </Line>
      ) : null}
      {problem && !read.has(problem) ? (
        <Line text={problem} role="alert" close={() => putAside(problem, true)}>
          {failed ? (
            <Button small onPress={() => void saveAs()}>
              {t("save.as")}
            </Button>
          ) : null}
          {isProtected ? (
            <Button small onPress={() => void saveOverProtection()}>
              {t("save.replaceProtected")}
            </Button>
          ) : null}
        </Line>
      ) : null}
      {text ? <Line text={text} news={news ?? false} role={news ? "status" : "alert"} close={dismiss} /> : null}
    </>
  );
}

function Line({
  text,
  news = false,
  role,
  close,
  children,
}: {
  text: string;
  news?: boolean;
  role: "alert" | "status";
  close: () => void;
  /** What can be done about it. */
  children?: ReactNode;
}) {
  const t = useT();
  return (
    <p className="notice-line" data-news={news || undefined} role={role}>
      <span>{text}</span>
      {children}
      <Button look="quiet" small aria-label={t("close")} onPress={close}>
        <Icon name="close" />
      </Button>
    </p>
  );
}
