/** Getting the database, and what is in it. */
import { type ReactNode, useState } from "react";
import { Label, ProgressBar } from "react-aria-components";
import { shell } from "../core/transport";
import type { LookupStage } from "../generated/LookupStage";
import type { LookupStatus } from "../generated/LookupStatus";
import { language, said, useT } from "../i18n";
import { Button } from "../parts";
import { bytes } from "./sizes";
import { download, pause, remove, takeFile, useLookup } from "./state";

const LICENCE = "https://nmrshiftdb.nmr.uni-koeln.de/nmrshiftdbhtml/nmrshiftdb2datalicense.txt";

const COCONUT = 1_080_183;
const MEASURED = 33_344;

type Working = Extract<LookupStage, { is: "working" }>;
type Ready = Extract<LookupStage, { is: "ready" }>;

export function GetDatabase({ status }: { status: LookupStatus }) {
  const t = useT();
  const refused = useLookup(s => s.trouble);
  const { stage, offer } = status;
  const trouble = refused ?? (status.trouble ? said(status.trouble) : null);
  const tight = offer.free !== null && offer.free < offer.needed;
  return (
    <div className="lookup-get">
      <h3>{t(stage.is === "working" ? "lookup.coming" : "lookup.absent")}</h3>
      <p>
        {t("lookup.absentText", {
          coconut: COCONUT.toLocaleString(language()),
          measured: MEASURED.toLocaleString(language()),
        })}
      </p>
      {stage.is === "working" ? (
        <Progress stage={stage} />
      ) : (
        <>
          <dl className="lookup-facts">
            <Fact name={t("lookup.size")}>
              {t("lookup.sizeText", { size: bytes(offer.download), host: offer.host })}
            </Fact>
            <Fact name={t("lookup.room")}>
              {t("lookup.roomText", { size: bytes(offer.installed), needed: bytes(offer.needed) })}{" "}
              {offer.free === null ? null : (
                <span className={tight ? "alarm" : undefined}>
                  {t(tight ? "lookup.notEnough" : "lookup.free", { free: bytes(offer.free) })}
                </span>
              )}
            </Fact>
            <Fact name={t("lookup.sent")}>{t("lookup.sentText")}</Fact>
          </dl>
          {trouble ? (
            <p role="alert" className="alarm">
              {trouble}
            </p>
          ) : null}
          {stage.is === "begun" ? (
            <p>{t("lookup.part", { held: bytes(stage.held), size: bytes(offer.download) })}</p>
          ) : null}
          <div className="lookup-actions">
            <Button look="primary" isDisabled={tight} onPress={() => void download()}>
              {stage.is === "begun" ? t("lookup.continue") : t("lookup.download", { size: bytes(offer.download) })}
            </Button>
            {stage.is === "begun" ? <Button onPress={() => void remove()}>{t("lookup.discard")}</Button> : null}
            <Button
              look="quiet"
              hint={t("lookup.useFileHint")}
              onPress={async () => {
                const [path] = await shell.pickData(false);
                if (path) await takeFile(path);
              }}
            >
              {t("lookup.useFile")}
            </Button>
          </div>
        </>
      )}
      <Sources release="COCONUT 2.0" predictor="shiftpred" coconut={COCONUT} measured={MEASURED} />
      <p className="small soft">{t("lookup.aboutMade", { name: offer.name, doi: offer.doi })}</p>
    </div>
  );
}

function Fact({ name, children }: { name: string; children: ReactNode }) {
  return (
    <div>
      <dt className="soft">{name}</dt>
      <dd>{children}</dd>
    </div>
  );
}

function Progress({ stage }: { stage: Working }) {
  const t = useT();
  const { work, done, total, speed } = stage;
  // The list of shifts is counted in shifts, everything else in bytes.
  const amount = (n: number) => (work === "preparing" ? n.toLocaleString(language()) : bytes(n));
  const parts = [t("lookup.progress", { done: amount(done), total: amount(total) })];
  if (work === "downloading" && speed) {
    parts.push(t("lookup.speed", { speed: bytes(speed) }));
    parts.push(t("lookup.minutes", { n: Math.max(1, Math.round((total - done) / speed / 60)) }));
  }
  return (
    <>
      <ProgressBar className="lookup-progress" value={done} maxValue={Math.max(1, total)} valueLabel={parts.join(", ")}>
        {({ percentage, valueText }) => (
          <>
            <Label>{t(`lookup.${work}`)}</Label>
            <div className="lookup-track">
              <div className="lookup-done" style={{ width: `${percentage ?? 0}%` }} />
            </div>
            <span className="small soft">{valueText}</span>
          </>
        )}
      </ProgressBar>
      <p className="small soft">{t("lookup.closing")}</p>
      <div className="lookup-actions">
        <Button onPress={() => void pause()}>{t("lookup.pause")}</Button>
      </div>
    </>
  );
}

function Sources({
  release,
  predictor,
  coconut,
  measured,
}: {
  release: string;
  predictor: string;
  coconut: number;
  measured: number;
}) {
  const t = useT();
  return (
    <ul className="lookup-sources small">
      <li>
        {t("lookup.aboutCoconut", { release, predictor, n: coconut })}{" "}
        <Link to="https://coconut.naturalproducts.net">{t("lookup.source")}</Link>
      </li>
      <li>
        {t("lookup.aboutNmrshiftdb", { n: measured })} <Link to={LICENCE}>{t("lookup.licence")}</Link>
      </li>
    </ul>
  );
}

export function Link({ to, children }: { to: string; children: ReactNode }) {
  return (
    <button type="button" className="lookup-link" onClick={() => shell.openExternal(to)}>
      {children}
    </button>
  );
}

export function AboutData({ status, stage }: { status: LookupStatus; stage: Ready }) {
  const t = useT();
  const [sure, setSure] = useState(false);
  const { contents, name, file } = stage;
  return (
    <section className="lookup-about selectable" aria-label={t("lookup.about")}>
      <h3>{t("lookup.about")}</h3>
      <Sources
        release={contents.release ?? "COCONUT"}
        predictor={contents.predictor ?? "shiftpred"}
        coconut={contents.coconut}
        measured={contents.nmrshiftdb}
      />
      <p>
        {t("lookup.aboutMade", { name, doi: status.offer.doi })}{" "}
        <Link to={`https://doi.org/${status.offer.doi}`}>{t("lookup.source")}</Link>
      </p>
      <p>{file ? t("lookup.where", { file }) : t("lookup.takes", { size: bytes(status.offer.installed) })}</p>
      <div className="lookup-actions">
        {file ? (
          <Button onPress={() => void remove()}>{t("lookup.forget")}</Button>
        ) : sure ? (
          <>
            <Button onPress={() => void remove()}>{t("lookup.removeSure")}</Button>
            <Button look="quiet" onPress={() => setSure(false)}>
              {t("cancel")}
            </Button>
            <span className="soft">{t("lookup.removeText")}</span>
          </>
        ) : (
          <Button onPress={() => setSure(true)}>{t("lookup.remove")}</Button>
        )}
      </div>
    </section>
  );
}
