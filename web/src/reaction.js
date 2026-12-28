export function reactionImage(emoji) {
  if (/^\d{10,20}$/.test(emoji)) {
    return { src: `https://cdn.discordapp.com/emojis/${emoji}.png`, alt: "" };
  }

  // Twemoji keeps variation selectors only in joined sequences.
  const sequence = emoji.includes("\u200d") ? emoji : emoji.replaceAll("\ufe0f", "");
  const id = Array.from(sequence, char => char.codePointAt(0).toString(16)).join("-");
  return { src: `https://cdn.jsdelivr.net/gh/jdecked/twemoji@17.0.2/assets/svg/${id}.svg`, alt: emoji };
}
