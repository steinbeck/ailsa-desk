import { Interrupted, RecentList } from "../around/RecentList";
import { UpdateNews, UpdateQuestion } from "../around/Update";
import { onDrop, oneDialog, openFiles, openName, openProject, openSpectra } from "../core/actions";
import { request } from "../core/client";
import { attempt, useNotice } from "../core/notice";
import { usePreferences } from "../core/preferences";
import { useT } from "../i18n";
import { openLookup } from "../lookup/open";
import { Button } from "../parts";
import { beginTour, resumeTour } from "../tour/state";

/** What is there before a project is: the way in. */
export function Start() {
  const t = useT();
  const notice = useNotice(s => s.text);
  const going = usePreferences(s => s.tour.step !== null);
  return (
    <main className="start" data-help="start" onDragOver={e => e.preventDefault()} onDrop={onDrop}>
      <Island />
      <div className="start-text">
        <h1>{t("start.title")}</h1>
        <Interrupted />
        <p>{t("start.lead")}</p>
        <div className="start-actions">
          <Button look="primary" onPress={() => void openSpectra()}>
            {openName()}
          </Button>
          {oneDialog ? null : <Button onPress={() => void openFiles()}>{t("start.openFiles")}</Button>}
          <Button onPress={() => void openProject()}>{t("start.openProject")}</Button>
          <Button look="quiet" onPress={() => void attempt(request("project.new"))}>
            {t("start.empty")}
          </Button>
          <Button look="quiet" onPress={openLookup}>
            {t("lookup.open")}
          </Button>
        </div>
        <p className="start-example">
          {going ? (
            <>
              <Button onPress={() => void resumeTour()}>{t("tour.resume")}</Button>
              <Button look="quiet" onPress={() => void beginTour()}>
                {t("tour.again")}
              </Button>
            </>
          ) : (
            <Button onPress={() => void beginTour()}>{t("start.example")}</Button>
          )}
          <span className="small soft">{t("start.exampleText")}</span>
        </p>
        <RecentList />
        <UpdateQuestion />
        <UpdateNews />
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
