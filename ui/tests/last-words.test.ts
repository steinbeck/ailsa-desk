/** The bar shows the last sentences of the AI; shifts are full of decimal points. */
import { expect, test } from "vitest";

import { lastWords } from "../src/ai/words";

test("the last two sentences, whole", () => {
  expect(
    lastWords(
      "I look. There are fifteen lines for fourteen carbons. The weakest, at 29.71 ppm, has no proton partner.",
    ),
  ).toBe("There are fifteen lines for fourteen carbons. The weakest, at 29.71 ppm, has no proton partner.");
  expect(lastWords("First.\n\n**Now** the HMBC: 0.93/163.1")).toBe("Now the HMBC: 0.93/163.1");
  expect(lastWords("Is it 2.5? Yes!")).toBe("Is it 2.5? Yes!");
  expect(lastWords("")).toBe("");
});
