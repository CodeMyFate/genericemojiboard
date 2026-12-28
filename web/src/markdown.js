import { fromMarkdown } from "mdast-util-from-markdown";
import { gfmStrikethroughFromMarkdown } from "mdast-util-gfm-strikethrough";
import { gfmStrikethrough } from "micromark-extension-gfm-strikethrough";

const options = {
  extensions: [gfmStrikethrough({ singleTilde: false })],
  mdastExtensions: [gfmStrikethroughFromMarkdown()],
};

function appendText(body, text, mentions) {
  let start = 0;
  for (const match of text.matchAll(/<@!?(\d+)>/g)) {
    const name = mentions?.[match[1]];
    if (!name) continue;
    const mention = document.createElement("span");
    mention.className = "mention";
    mention.textContent = "@" + name;
    body.append(text.slice(start, match.index), mention);
    start = match.index + match[0].length;
  }
  if (start < text.length) body.append(text.slice(start));
}

const tags = {
  paragraph: "p",
  strong: "strong",
  emphasis: "em",
  delete: "del",
  inlineCode: "code",
  code: "pre",
  blockquote: "blockquote",
  listItem: "li",
  break: "br",
  thematicBreak: "hr",
};

export function renderMessage(body, { text, mentions }) {
  function append(parent, node) {
    if (node.type === "text") return appendText(parent, node.value, mentions);

    let tag = tags[node.type];
    if (node.type === "strong" && text.startsWith("__", node.position.start.offset)) tag = "u";
    if (node.type === "heading") tag = "h" + node.depth;
    if (node.type === "list") tag = node.ordered ? "ol" : "ul";
    if (node.type === "link" && /^https?:\/\//i.test(node.url)) tag = "a";

    // Keep HTML, embedded images and unsupported links as literal text.
    if (!tag) {
      parent.append(text.slice(node.position.start.offset, node.position.end.offset));
      return;
    }

    const el = document.createElement(tag);
    if (tag === "a") {
      el.href = node.url;
      el.target = "_blank";
      el.rel = "noopener noreferrer";
    }
    if (tag === "ol") el.start = node.start;
    if (node.children) {
      for (const child of node.children) append(el, child);
    } else if (node.value) {
      el.textContent = node.value;
    }
    parent.append(el);
  }

  for (const node of fromMarkdown(text, options).children) append(body, node);
}
