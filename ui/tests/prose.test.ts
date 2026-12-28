/** Text of an AI: its marks become elements, and nothing in it becomes markup. */
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";
import { blocks, Prose } from "../src/parts/Prose";

const html = (text: string) => renderToStaticMarkup(createElement(Prose, { text }));

test("paragraphs, lists, tables, bold and code", () => {
  const text = [
    "The structure is `CC1CC1`.",
    "It rests on:",
    "- **methyl 1.08:** couples with 200.0",
    "  and 57.9",
    "- methyl 0.93",
    "",
    "1. first",
    "2) second",
    "",
    "| | C2 |",
    "|---|:-:|",
    "| measured | 163 |",
    "",
    "## Open",
    "Nothing else.",
  ].join("\n");
  expect(blocks(text).map(b => b.is)).toEqual(["text", "list", "list", "table", "head", "text"]);
  const made = html(text);
  expect(made).toContain("<code>CC1CC1</code>");
  expect(made).toContain("<li><strong>methyl 1.08:</strong> couples with 200.0 and 57.9</li>");
  expect(made).toContain("<ol><li>first</li><li>second</li></ol>");
  expect(made).toContain("<td>measured</td><td>163</td>");
  expect(made).not.toContain("---");
});

test("chemistry is not mistaken for marks, and markup stays text", () => {
  for (const same of ["CC1CCC2(C)C(=O)c3ccoc3CC12C", "2*3 and 4*5", "[C@@H](O)|x", "a -> b", "-5 ppm"])
    expect(html(same)).toBe(`<div class="prose"><p>${same.replace(">", "&gt;")}</p></div>`);
  expect(html('<img src=x onerror="alert(1)"> **<b>x</b>**')).not.toMatch(/<(img|b)[ >]/);
  expect(html("[here](javascript:alert(1))")).not.toContain("<a");
});
