import assert from "node:assert/strict";
import test from "node:test";
import { reactionImage } from "./src/reaction.js";

test("reaction images use Twemoji sequence names and preserve accessible text", () => {
  for (const [emoji, id] of [
    ["😭", "1f62d"],
    ["❤️", "2764"],
    ["👍🏽", "1f44d-1f3fd"],
    ["🏳️‍🌈", "1f3f3-fe0f-200d-1f308"],
  ]) {
    const { src, alt } = reactionImage(emoji);
    assert.ok(src.endsWith(`/assets/svg/${id}.svg`));
    assert.equal(alt, emoji);
  }
  assert.equal(reactionImage("123456789012345678").src, "https://cdn.discordapp.com/emojis/123456789012345678.png");
});
