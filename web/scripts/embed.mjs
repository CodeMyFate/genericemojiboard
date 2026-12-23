import { readFile, writeFile } from "node:fs/promises";

const page = await readFile(new URL("../dist/index.html", import.meta.url), "utf8");

// The Rust exporter embeds one HTML file, with scripts and styles inlined.
if (/<script\b[^>]*\bsrc=|<link\b[^>]*\brel=["']?(?:stylesheet|modulepreload)\b/.test(page)) {
  throw new Error("The Starboard page must include all scripts and styles inline.");
}

const generated = page.replace(/^<!doctype html>/i, "$&\n<!-- Generated from web/src by npm run build. -->\n");
await writeFile(new URL("../index.html", import.meta.url), generated);
