/** Small things the pages of the window share. */
import { Input, Label, TextField } from "react-aria-components";
import { useProject } from "../core/project";
import type { Command } from "../generated/Command";
import type { Origin } from "../generated/Origin";
import type { Text } from "../generated/Text";
import { said, useT } from "../i18n";
import { Button } from "../parts";
import { Icon } from "../parts/icons";
import { useConditions, useTrial, useWords } from "./data";

/** How many structures there are now, always in sight while conditions are changed. */
export function Now() {
  const t = useT();
  const words = useWords();
  const { now, counting } = useConditions();
  // Only LSD can answer for single conditions, whatever engine is chosen.
  const surge = useConditions(s => s.settings?.engine === "surge");
  // The number of the entries would be taken for that of the text.
  const byHand = useProject(s => s.live?.state.is === "by_hand");
  if (byHand) return <p className="conditions-now attention">{t("remains.byHand")}</p>;
  const text = now
    ? words(now, { some: "conditions.now", more: "conditions.nowMore", none: "conditions.nowNone" })
    : counting
      ? t("conditions.counting")
      : "";
  return (
    <p className="conditions-now" aria-live="polite" aria-busy={counting} data-old={counting || undefined}>
      {text}
      {surge && now ? <span className="small soft">{t("conditions.byLsd")}</span> : null}
    </p>
  );
}

/** What would be left without a condition. */
export function Carries({ id }: { id: string }) {
  const t = useT();
  const words = useWords();
  const now = useConditions(s => s.now);
  const without = useConditions(s => s.without.get(id));
  const counting = useConditions(s => s.counting);
  if (!now || !without) {
    return <span className="carries small soft">{t(counting ? "conditions.counting" : "conditions.uncounted")}</span>;
  }
  const same = now.complete && without.complete && now.structures === without.structures && now.structures > 0;
  // With nothing left, the conditions without which something fits are the suspects.
  const suspect = now.complete && now.structures === 0 && without.structures > 0;
  return (
    <span className={`carries small ${same ? "soft" : suspect ? "attention" : ""}`} data-old={counting || undefined}>
      {same
        ? t("conditions.idle")
        : words(without, {
            some: "conditions.without",
            more: "conditions.withoutMore",
            none: "conditions.withoutNone",
          })}
    </span>
  );
}

/** What an entry would leave, before it is one. */
export function Trial({ command }: { command: Command | null }) {
  const words = useWords();
  const effect = useTrial(command);
  return (
    <p className="trial small" aria-live="polite">
      {effect
        ? words(effect, { some: "conditions.leaves", more: "conditions.leavesMore", none: "conditions.leavesNone" })
        : ""}
    </p>
  );
}

/** Who entered it and why. */
export function Basis({ basis, origin }: { basis: Text; origin: Origin }) {
  const t = useT();
  const reason = said(basis);
  const who = origin.from === "ai" ? "record.ai" : origin.from === "computed" ? "conditions.proposed" : null;
  if (!who && !reason) return null;
  return (
    <span className="basis small soft">
      {who ? <span className="step-who">{t(who)}</span> : null}
      {reason}
    </span>
  );
}

export function RemoveButton({ what, onPress }: { what: string; onPress: () => void }) {
  const t = useT();
  return (
    <Button
      look="quiet"
      small
      aria-label={t("conditions.removeWhat", { what })}
      hint={t("conditions.remove")}
      onPress={onPress}
    >
      <Icon name="close" />
    </Button>
  );
}

export function Why({ value, onChange }: { value: string; onChange: (value: string) => void }) {
  const t = useT();
  return (
    <TextField className="why" value={value} onChange={onChange}>
      <Label>{t("conditions.why")}</Label>
      <Input className="field" />
    </TextField>
  );
}
