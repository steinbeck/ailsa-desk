/** The diagnostic report: the user reads all of it before anybody else does. Nothing is sent from here. */
import { useEffect, useState } from "react";
import { TextArea, TextField } from "react-aria-components";
import { request } from "../core/client";
import { attempt } from "../core/notice";
import { shell } from "../core/transport";
import { useT } from "../i18n";
import { Button } from "../parts";
import { Window } from "../parts/Window";

export function DiagnosticsWindow() {
  const t = useT();
  return (
    <Window name="diagnostics" title={t("diagnostics.title")} size="text">
      <Report />
    </Window>
  );
}

function Report() {
  const t = useT();
  const [text, setText] = useState("");
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    void (async () => {
      const info = (await shell.info?.().catch(() => null)) ?? {};
      const window = {
        Browser: navigator.userAgent.match(/(Chrome|Safari|Firefox)\/[\d.]+/)?.[0].replace("/", " ") ?? "unknown",
        ...info,
      };
      setText((await attempt(request<string>("diagnostics.report", { window }))) ?? "");
    })();
  }, []);
  return (
    <div className="window-body diagnostics">
      <p>{t("diagnostics.text")}</p>
      <TextField value={text} isReadOnly aria-label={t("diagnostics.title")} className="diagnostics-field">
        <TextArea className="field diagnostics-report" rows={18} />
      </TextField>
      <div className="form-end">
        <Button look="quiet" onPress={() => shell.openExternal("https://github.com/steinbeck/ailsa-desk/issues")}>
          {t("diagnostics.issues")}
        </Button>
        <span role="status" className="soft">
          {copied ? t("diagnostics.copied") : ""}
        </span>
        <Button
          look="primary"
          isDisabled={!text}
          onPress={() => void navigator.clipboard.writeText(text).then(() => setCopied(true))}
        >
          {t("diagnostics.copy")}
        </Button>
      </div>
    </div>
  );
}
