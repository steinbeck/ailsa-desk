# Questions to the person

Where the app or an AI waits for somebody, and the rules for it (decisions D-127 to D-129).

1. **What the data say is not asked.** Formula in a file of its own, solvent, kinds of experiments: taken as they stand, with the source beside
   them, and open to correction at any time.
2. **Never two questions at once, and each in one place.** The first keeps its place until it is answered, the others wait.
3. **What the app asks or knows, an AI does not ask.** While the app asks, `ask_user` and wishes of an AI are held back in the core
   (`Link::until_the_app_has_its_answer`), and no run begins, neither one that works nor one that reviews (`formula_open`).
4. **An AI does not change a formula that is entered,** whoever entered it. If it does not fit the spectra, it says so with the reason. `sample.set`
   refuses the change, and no agreement is asked for.

## Every place

Waiting means: something does not go on, or a row of questions does not, before the person answers.

| Who waits, for what | Where it stands | Order |
|---|---|---|
| The app: which formula is right, if files, or a file and the entry, disagree; whether the formula of a structure, or of a file that may belong to another sample, counts | the line at the top (`panels/FormulaQuestion.tsx`); while the window that starts an AI is open, there, alone, before everything else in it | queue in `core/asking.ts` |
| An AI: a question in words (`ask_user`) | the line at the top (`ai/AiBar.tsx`). Answered in words, or by doing in the app what it asks for | queue; held back in the core while the app asks |
| An AI: agreement to change what a person decided | the line at the top. Only a clear yes or no counts | the same |
| A program from outside: admission to this project | below the line at the top (`outside/Question.tsx`) | queue |
| The start of an AI: agreement to what is sent, limit, a missing formula | one window that the person opened | queue: meanwhile nobody else asks. If a question was open before, the window says so and asks nothing |
| A file would be replaced, unsaved work deleted | a window of its own over everything, about what the person has just pressed | answered before anything else can be pressed |
| Whether the app may look for new versions | the start screen, once | after an interrupted project has been dealt with |
| Dialogs of the system: open, save | the system | as above |

**No question, and therefore not in the queue:** the guide at the top ("Next question") suggests the next step for somebody who works by hand. It can be
put aside, blocks nothing, and is silent as soon as anybody in the table waits. Notes about the file ("could not be saved") and news stand in lines of
their own, because they must not wait behind a question.

## Looked at, and not asked

| | |
|---|---|
| Solvent | from the spectra if they name one and the same; otherwise each spectrum keeps its own. An AI is no longer told to ask the user about one the app does not know: its lines show in the 13C spectrum |
| Kind of an experiment | from the pulse sequence and the axes. It can be corrected with a click; where it is unknown, the spectrum says so |
| Two formulas that are the same in another way of writing | one |
| A formula somebody typed while the question stood there, or over the one from the file | the answer. Nobody is asked about the other one again |

If you add something that waits for a person: give it a place in this table, and a turn with `useTurn` if it is not a window the person opened.
`e2e/flows/13-one-question.mjs` counts what is open at once.
