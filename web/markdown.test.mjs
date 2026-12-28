import assert from "node:assert/strict";
import { test } from "node:test";
import { renderMessage } from "./src/markdown.js";

test("formats Discord messages without interpreting names, code or HTML as markup", t => {
  const elements = [];
  t.after(() => { delete globalThis.document; });
  globalThis.document = {
    createElement(tag) {
      const el = { tag, children: [], append(...items) { this.children.push(...items); } };
      elements.push(el);
      return el;
    },
  };
  const body = document.createElement("div");
  renderMessage(body, {
    text: "**Hello *world* <@!123>** __under__ ~~gone~~ `<@123>`\n\n[site](https://example.org) [bad](javascript:alert) <img src=x>",
    mentions: { 123: "**Alex**" },
  });
  assert.deepEqual(elements.map(el => el.tag), ["div", "p", "strong", "em", "span", "u", "del", "code", "p", "a"]);
  assert.equal(elements[4].textContent, "@**Alex**");
  assert.equal(elements[7].textContent, "<@123>");
  assert.equal(elements[9].href, "https://example.org");
});
