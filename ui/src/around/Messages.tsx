/**
 * What there is to say about the file of the project and about what did not work. It has lines of its own below the bar: a
 * sentence with two names of files in it would push everything else out of the bar.
 */
import { create } from "zustand";
import { dismiss, useNotice } from "../core/notice";
import { useProject } from "../core/project";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";

/** The sentence about the file that was put aside; another one is shown again. */
const useAside = create<{ text: string | null }>(() => ({ text: null }));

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
  const aside = useAside(s => s.text);
  const word = t(upToDate ? "save.done" : problem ? "save.failed" : "save.pending");
  if (!problem) return <span className="save-word">{word}</span>;
  const open = aside !== problem;
  return (
    <Button
      look="quiet"
      small
      className="save-word"
      aria-expanded={open}
      hint={open ? undefined : problem}
      onPress={() => useAside.setState({ text: open ? problem : null })}
    >
      {word}
    </Button>
  );
}

export function Messages() {
  const { text, news } = useNotice();
  const problem = useFileProblem();
  const aside = useAside(s => s.text);
  return (
    <>
      {problem && problem !== aside ? (
        <Line text={problem} role="alert" close={() => useAside.setState({ text: problem })} />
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
}: {
  text: string;
  news?: boolean;
  role: "alert" | "status";
  close: () => void;
}) {
  const t = useT();
  return (
    <p className="notice-line" data-news={news || undefined} role={role}>
      <span>{text}</span>
      <Button look="quiet" small aria-label={t("close")} onPress={close}>
        <Icon name="close" />
      </Button>
    </p>
  );
}
