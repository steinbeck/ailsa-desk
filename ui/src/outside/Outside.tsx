/** Part of the settings: whether programs from outside may ask, and how they learn of the tools. */
import { useEffect, useState } from "react";
import { request } from "../core/client";
import { setPreferences, usePreferences } from "../core/preferences";
import type { Invitation } from "../generated/Invitation";
import { useT } from "../i18n";
import { Button } from "../parts";
import { OnOff } from "../parts/fields";

export function Outside() {
  const t = useT();
  const on = usePreferences(s => s.ai.visitors);
  const [how, setHow] = useState<Invitation | null>(null);
  useEffect(() => {
    if (on) void request<Invitation>("ai.outside").then(setHow);
  }, [on]);
  return (
    <>
      <h3>{t("outside.title")}</h3>
      <OnOff
        label={t("outside.allow")}
        hint={t("outside.allowHint")}
        value={on}
        onChange={visitors => void setPreferences({ ai: { visitors } })}
      />
      {on && how ? (
        <>
          <Recipe label={t("outside.claudeCode")} text={how.claude_code} />
          <Recipe label={t("outside.claudeDesktop")} text={how.claude_desktop} />
        </>
      ) : null}
    </>
  );
}

function Recipe({ label, text }: { label: string; text: string }) {
  const t = useT();
  const [copied, setCopied] = useState(false);
  return (
    <div className="recipe">
      <span className="small">{label}</span>
      <pre>{text}</pre>
      <Button
        small
        onPress={async () => {
          await navigator.clipboard.writeText(text);
          setCopied(true);
          setTimeout(() => setCopied(false), 2000);
        }}
      >
        {t(copied ? "outside.copied" : "outside.copy")}
      </Button>
    </div>
  );
}
