/** A question that has to be answered before something goes on, such as whether a file may be replaced. */
import { create } from "zustand";

interface Asked {
  text: string;
  /** What the button says that lets it happen. */
  yes: string;
  answer: (yes: boolean) => void;
}

export const useQuestion = create<{ asked: Asked | null }>(() => ({ asked: null }));

/** Asks in a window of its own. Closing it means no. */
export function ask(text: string, yes: string): Promise<boolean> {
  return new Promise(resolve => {
    useQuestion.getState().asked?.answer(false);
    useQuestion.setState({
      asked: {
        text,
        yes,
        answer: given => {
          useQuestion.setState({ asked: null });
          resolve(given);
        },
      },
    });
  });
}
