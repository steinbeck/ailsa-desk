/** What an import could not read, with the reason and, for files of other programs, the way to get the data out. */
import { useEffect, useState } from "react";
import { request } from "../core/client";
import { useProject } from "../core/project";
import type { ImportReport } from "../generated/ImportReport";
import type { Unread } from "../generated/Unread";
import { said, useT } from "../i18n";
import { Button, Disclose } from "../parts";

interface Report extends ImportReport {
  id: string;
  name: string;
}

const known = new Map<string, Promise<ImportReport>>();

function useReports(): readonly Report[] {
  const sources = useProject(s => s.entities);
  const path = useProject(s => s.opened);
  const list = [...sources.values()].filter(e => e.type === "source");
  const names = list.map(s => `${s.id} ${s.name}`).join("\n");
  const [reports, setReports] = useState<readonly Report[]>([]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `names` stands for the sources
  useEffect(() => {
    let current = true;
    const asked = list.map(async ({ id, name }) => {
      const key = `${path} ${id} ${name}`;
      let answer = known.get(key);
      if (!answer) {
        answer = request<ImportReport>("import.report", { source: id });
        answer.catch(() => known.delete(key));
        known.set(key, answer);
      }
      return { id, name, ...(await answer) };
    });
    Promise.all(asked).then(
      all => current && setReports(all.filter(r => count(r) > 0)),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [names, path]);
  return reports;
}

function count(r: ImportReport): number {
  return r.recognised.length + r.damaged.length + r.others.length;
}

export function NotRead() {
  const t = useT();
  const reports = useReports();
  const n = reports.reduce((sum, r) => sum + count(r), 0);
  if (n === 0) return null;
  return (
    <Disclose
      label={t("import.notRead", { n })}
      button={
        <Button look="quiet" small className="not-read">
          {t("import.notRead", { n })}
        </Button>
      }
    >
      {() => (
        <div className="not-read-list">
          {/* Whole files that were chosen and are not there: nobody would look for them under the name of another one. */}
          {reports.some(r => r.others.length > 0) ? (
            <section>
              <h3>{t("import.others")}</h3>
              {reports.flatMap(r => r.others.map((u, i) => <Unopened key={`${r.id} ${i} ${u.path}`} file={u} />))}
            </section>
          ) : null}
          {reports.filter(hasParts).map(r => (
            <section key={r.id}>
              <h3>{t("import.from", { name: r.name })}</h3>
              {/* Several files of one program need its advice only once. */}
              {[...new Set(r.recognised.map(u => said(u.what)))].map(program => (
                <Recognised
                  key={program}
                  program={program}
                  files={r.recognised.filter(u => said(u.what) === program)}
                />
              ))}
              {r.damaged.map((u, i) => (
                <Unopened key={`${i} ${u.path}`} file={u} />
              ))}
              {r.ignored > 0 ? <p className="small soft">{t("import.ignored", { n: r.ignored })}</p> : null}
            </section>
          ))}
          <p className="small soft">{t("import.rest")}</p>
        </div>
      )}
    </Disclose>
  );
}

function hasParts(r: ImportReport): boolean {
  return r.recognised.length + r.damaged.length > 0;
}

function Unopened({ file }: { file: Unread }) {
  return (
    <div>
      <p>
        <span className="file-name">{file.path}</span> <span className="soft">{said(file.what)}</span>
      </p>
      {file.advice ? <p className="small">{said(file.advice)}</p> : null}
    </div>
  );
}

function Recognised({ program, files }: { program: string; files: readonly Unread[] }) {
  const t = useT();
  const advice = files[0]?.advice;
  return (
    <div>
      <p>
        {files.map((u, i) => (
          <span key={`${i} ${u.path}`} className="file-name">
            {u.path}{" "}
          </span>
        ))}
        <span className="soft">{t("import.program", { program })}</span>
      </p>
      {advice ? <p className="small">{said(advice)}</p> : null}
    </div>
  );
}
