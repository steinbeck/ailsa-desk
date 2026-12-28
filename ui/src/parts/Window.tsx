/** A window above the work: title, content, a way out. Esc and a click beside it close it as well. */
import type { ReactNode } from "react";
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
