/** A window above the work: title, content, a way out. Esc and a click beside it close it as well. */
import { type ReactNode, useEffect } from "react";
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { type Dialog as DialogName, openDialog, useStage } from "../core/stage";
import { useT } from "../i18n";
import { Button } from ".";
import { Icon } from "./icons";
import { Safe } from "./Safe";

export function Window({
  name,
  title,
  size = "wide",
  children,
}: {
  name: DialogName;
  title: string;
  size?: "wide" | "text" | "large";
  children: ReactNode;
}) {
  const t = useT();
  const open = useStage(s => s.dialog === name);
  // A control that goes away or is switched off by being used takes the focus with it; Esc has to work all the same.
  useEffect(() => {
    if (!open) return;
    const close = (e: KeyboardEvent) => {
      if (e.key === "Escape" && document.activeElement === document.body) openDialog(null);
    };
    document.addEventListener("keydown", close);
    return () => document.removeEventListener("keydown", close);
  }, [open]);
  return (
    <ModalOverlay className="veil" isOpen={open} onOpenChange={o => o || openDialog(null)} isDismissable>
      <Modal className={`popover window window-${size}`}>
        <Dialog className="dialog window-dialog">
          <header className="window-head">
            <Heading slot="title" level={2}>
              {title}
            </Heading>
            <Button look="quiet" small aria-label={t("close")} onPress={() => openDialog(null)}>
              <Icon name="close" />
            </Button>
          </header>
          <Safe>{children}</Safe>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}
