/** Text for the supporting information: choose the journal, read what does not add up, copy or save. */
import { useEffect, useState } from "react";
import {
  Checkbox,
  Dialog,
  DialogTrigger,
  Modal,
  ModalOverlay,
  Tab,
  TabList,
  TabPanel,
  Tabs,
} from "react-aria-components";
import { request } from "../../core/client";
import { attempt } from "../../core/notice";
import { savedText, saveExport } from "../../core/output";
import type { JournalText } from "../../generated/JournalText";
import type { Span } from "../../generated/Span";
import type { Style } from "../../generated/Style";
import { said, useT } from "../../i18n";
import { Button } from "../../parts";
import { Icon } from "../../parts/icons";

const STYLES: readonly [Style, string][] = [
  ["acs", "ACS"],
  ["rsc", "RSC"],
  ["wiley", "Wiley"],
  ["j_nat_prod", "J. Nat. Prod."],
];

export function JournalButton() {
  const t = useT();
  return (
    <DialogTrigger>
      <Button>{t("export.journal")}</Button>
      <ModalOverlay className="sheet-behind" isDismissable>
        <Modal className="sheet">
          <Dialog className="sheet-inside" aria-label={t("journal.title")}>
            {({ close }) => <Sheet close={close} />}
          </Dialog>
        </Modal>
      </ModalOverlay>
    </DialogTrigger>
  );
}

async function copy(text: JournalText): Promise<void> {
  // Word takes the HTML with raised figures and italics, everything else the plain text.
  const as = (type: string, content: string) => new Blob([content], { type });
  await navigator.clipboard.write([
    new ClipboardItem({ "text/html": as("text/html", text.html), "text/plain": as("text/plain", text.text) }),
  ]);
}

function Sheet({ close }: { close: () => void }) {
  const t = useT();
  const [style, setStyle] = useState<Style>("acs");
  const [positions, setPositions] = useState(false);
  const [text, setText] = useState<JournalText | null>(null);
  const [done, setDone] = useState<string | null>(null);
  useEffect(() => {
    let current = true;
    setDone(null);
    void attempt(request<JournalText>("journal_text", { style, positions })).then(r => current && setText(r));
    return () => {
      current = false;
    };
  }, [style, positions]);
  const empty = text !== null && text.text.trim() === "";
  return (
    <>
      <header>
        <h2>{t("journal.title")}</h2>
        <Button look="quiet" small aria-label={t("close")} onPress={close}>
          <Icon name="close" />
        </Button>
      </header>
      <Tabs className="sheet-tabs" selectedKey={style} onSelectionChange={key => setStyle(key as Style)}>
        <div className="sheet-choice">
          <TabList aria-label={t("journal.style")} className="segments">
            {STYLES.map(([key, name]) => (
              <Tab key={key} id={key} className="segment">
                {name}
              </Tab>
            ))}
          </TabList>
          <Checkbox className="tick" isSelected={positions} onChange={setPositions}>
            <span className="tick-box" aria-hidden="true" />
            {t("journal.positions")}
          </Checkbox>
        </div>
        <TabPanel id={style} className="scroll journal selectable">
          {empty ? <p className="soft">{t("journal.empty")}</p> : text ? <Preview text={text} /> : null}
        </TabPanel>
      </Tabs>
      {text && !empty && text.notes.length > 0 ? (
        <div className="journal-notes small">
          <h3>{t("journal.check")}</h3>
          <ul>
            {text.notes.map((note, i) => (
              <li key={i}>{said(note.text)}</li>
            ))}
          </ul>
        </div>
      ) : null}
      <footer>
        <p className="small soft" role="status">
          {done}
        </p>
        <Button
          isDisabled={!text || empty}
          onPress={async () => {
            const name = await saveExport({ what: "journal", style, positions }, t("export.fileText"), [
              "docx",
              "html",
              "txt",
            ]);
            if (name) setDone(savedText(name));
          }}
        >
          {t("journal.save")}
        </Button>
        <Button
          look="primary"
          isDisabled={!text || empty}
          onPress={async () => {
            if (text && (await attempt(copy(text).then(() => true)))) setDone(t("journal.copied"));
          }}
        >
          {t("journal.copy")}
        </Button>
      </footer>
    </>
  );
}

function Preview({ text }: { text: JournalText }) {
  const { lines, table } = text.document;
  return (
    <>
      {lines.map((line, i) => (
        <p key={i}>
          <Rich line={line} />
        </p>
      ))}
      {table ? (
        <>
          <p>
            <Rich line={table.title} />
          </p>
          <table>
            <thead>
              <tr>
                {table.head.map((cell, i) => (
                  <th key={i} scope="col">
                    <Rich line={cell} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {table.rows.map((row, i) => (
                <tr key={i}>
                  {row.map((cell, k) => (
                    <td key={k}>
                      <Rich line={cell} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
          {table.notes.map((note, i) => (
            <p key={i} className="small">
              <Rich line={note} />
            </p>
          ))}
        </>
      ) : null}
    </>
  );
}

function Rich({ line }: { line: readonly Span[] }) {
  return line.map((span, i) => {
    switch (span.look) {
      case "raised":
        return <sup key={i}>{span.text}</sup>;
      case "lowered":
        return <sub key={i}>{span.text}</sub>;
      case "italic":
        return <i key={i}>{span.text}</i>;
      case "bold":
        return <b key={i}>{span.text}</b>;
      default:
        return <span key={i}>{span.text}</span>;
    }
  });
}
