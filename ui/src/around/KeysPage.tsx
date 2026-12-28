/** Mouse wheel and keys: a preset for the wheel, and every action with its key, which can be changed or switched off. */
import { useState } from "react";
import { type Action, allActions, keysOf } from "../core/actionList";
import { isLetterKey, keyLabel, keyOfPress } from "../core/keys";
import { setPreferences, usePreferences } from "../core/preferences";
import { useT } from "../i18n";
import { Button } from "../parts";
import { Choice, OnOff } from "../parts/fields";

export function KeysPage() {
  const t = useT();
  const { wheel, letter_keys } = usePreferences();
  // Keys changed show up at once.
  usePreferences(s => s.keys);
  const [problem, setProblem] = useState<{ id: string; text: string } | null>(null);
  const change = (action: Action, key: string | null) => {
    setProblem(null);
    if (key) {
      const scope = action.scope ?? "window";
      if (scope === "window" && isLetterKey(key)) {
        setProblem({ id: action.id, text: t("keys.needsModifier") });
        return;
      }
      const other = allActions().find(
        a => a.id !== action.id && (a.scope ?? "window") === scope && keysOf(a).split(" ").includes(key),
      );
      if (other) {
        setProblem({ id: action.id, text: t("keys.taken", { key: keyLabel(key), what: other.name() }) });
        return;
      }
    }
    void setPreferences({ keys: { [action.id]: key } });
  };
  return (
    <>
      <Choice
        label={t("settings.wheel")}
        hint={t(wheel === "level" ? "settings.wheelLevelHint" : "settings.wheelZoomHint")}
        options={[
          { key: "level", text: t("settings.wheelLevel") },
          { key: "zoom", text: t("settings.wheelZoom") },
        ]}
        value={wheel}
        onChange={v => void setPreferences({ wheel: v })}
      />
      <OnOff
        label={t("settings.letterKeys")}
        hint={t("settings.letterKeysHint")}
        value={letter_keys}
        onChange={v => void setPreferences({ letter_keys: v })}
      />
      <h3>{t("keys.title")}</h3>
      <p className="small soft">{t("keys.how")}</p>
      <table className="keys">
        <tbody>
          {allActions().map(a => (
            <KeyRow key={a.id} action={a} change={change} problem={problem?.id === a.id ? problem.text : null} />
          ))}
        </tbody>
      </table>
    </>
  );
}

function KeyRow({
  action,
  change,
  problem,
}: {
  action: Action;
  change: (action: Action, key: string | null) => void;
  problem: string | null;
}) {
  const t = useT();
  const [listening, setListening] = useState(false);
  const keys = keysOf(action);
  const own = usePreferences(s => action.id in s.keys);
  return (
    <tr>
      <th scope="row">
        {action.name()}
        {action.scope && action.scope !== "window" ? (
          <span className="small soft"> {t(`keys.scope.${action.scope}`)}</span>
        ) : null}
        {problem ? (
          <span className="small attention key-problem" role="alert">
            {problem}
          </span>
        ) : null}
      </th>
      <td>
        <button
          type="button"
          className="button small key-button"
          aria-label={t("keys.change", { what: action.name(), key: keys ? keyLabel(keys) : t("keys.none") })}
          data-listening={listening || undefined}
          onClick={() => setListening(true)}
          onBlur={() => setListening(false)}
          onKeyDown={e => {
            if (!listening) return;
            // Tab goes on, so that nobody is caught here.
            if (e.key === "Tab") return;
            e.preventDefault();
            e.stopPropagation();
            const key = keyOfPress(e.nativeEvent);
            if (key === null) return;
            setListening(false);
            if (key === "Escape") return;
            change(action, key === "Backspace" || key === "Delete" ? "" : key);
          }}
        >
          {listening ? t("keys.press") : keys ? keyLabel(keys) : t("keys.none")}
        </button>
      </td>
      <td>
        {own ? (
          <Button
            look="quiet"
            small
            aria-label={t("keys.resetOne", { what: action.name() })}
            onPress={() => change(action, null)}
          >
            {t("keys.reset")}
          </Button>
        ) : null}
      </td>
    </tr>
  );
}
