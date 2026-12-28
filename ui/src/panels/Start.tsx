import { request } from "../core/client";
import { attempt, useNotice } from "../core/notice";
import { shell } from "../core/transport";
import { useT } from "../i18n";
import { Button } from "../parts";

/** What is there before a project is: the way in. */
export function Start() {
  const t = useT();
  const notice = useNotice(s => s.text);
  return (
    <main className="start">
      <Island />
      <div className="start-text">
        <h1>{t("start.title")}</h1>
        <p>{t("start.lead")}</p>
        <div className="start-actions">
          <Button look="primary" onPress={() => void shell.pickData(true)}>
            {t("start.openFolder")}
          </Button>
          <Button
            onPress={async () => {
              const path = await shell.pickProject();
              if (path) await attempt(request("project.open", { path }));
            }}
          >
            {t("start.openProject")}
          </Button>
          <Button look="quiet" onPress={() => void attempt(request("project.new"))}>
            {t("start.empty")}
          </Button>
        </div>
        {notice ? (
          <p role="alert" className="alarm">
            {notice}
          </p>
        ) : null}
      </div>
    </main>
  );
}

/** Contour lines of an island, drawn like the cross-peak of a 2D spectrum. */
function Island() {
  const rings = [0, 1, 2, 3, 4, 5, 6, 7];
  return (
    <svg className="island" viewBox="-130 -110 260 220" aria-hidden="true">
      {rings.map(i => {
        const s = 1 - i * 0.115;
        const points = Array.from({ length: 73 }, (_, k) => {
          const a = (k / 72) * 2 * Math.PI;
          const r =
            88 +
            11 * Math.cos(2 * a + 0.5) +
            (7 - i) * 0.9 * Math.cos(3 * a - 0.8) +
            (6 - i * 0.7) * Math.sin(5 * a + 0.4);
          return `${(r * 1.18 * s * Math.cos(a) + i * 2.6).toFixed(1)},${(r * 0.9 * s * Math.sin(a) - i * 2.2).toFixed(1)}`;
        });
        return <polygon key={i} points={points.join(" ")} className={i === 0 ? "coast" : "contour"} />;
      })}
    </svg>
  );
}
