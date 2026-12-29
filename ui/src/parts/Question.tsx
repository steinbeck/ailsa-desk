/** Shows the question asked with `ask`. The safe answer has the focus. */
import { Dialog, Heading, Modal, ModalOverlay } from "react-aria-components";
import { useQuestion } from "../core/question";
import { useT } from "../i18n";
import { Button } from ".";

export function Question() {
  const t = useT();
  const asked = useQuestion(s => s.asked);
  if (!asked) return null;
  return (
    <ModalOverlay className="veil" isOpen onOpenChange={open => open || asked.answer(false)} isDismissable>
      <Modal className="popover window question">
        <Dialog className="dialog" role="alertdialog">
          <Heading slot="title" level={2} className="question-text">
            {asked.text}
          </Heading>
          <div className="form-end">
            <Button autoFocus onPress={() => asked.answer(false)}>
              {t("cancel")}
            </Button>
            <Button look="primary" onPress={() => asked.answer(true)}>
              {asked.yes}
            </Button>
          </div>
        </Dialog>
      </Modal>
    </ModalOverlay>
  );
}
