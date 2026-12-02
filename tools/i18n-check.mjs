// Every text the interface shows has a German translation (D12): the hints of the Rust core
// (`.hint("…")`) and the texts of the interface (`t("…")`, `<T text="…">`). Run: node tools/i18n-check.mjs
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const files = (dir, ext) =>
  readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? files(path, ext) : path.endsWith(ext) ? [path] : [];
  });

const dictionary = readFileSync("src/i18n.de.ts", "utf8");
const keys = new Set([...dictionary.matchAll(/^\s*(?:"((?:[^"\\]|\\.)*)"|(\w+))\s*:/gm)].map((m) => (m[1] ?? m[2]).replace(/\\"/g, '"')));

const wanted = new Map();
for (const file of files("crates", ".rs").concat(files("src-tauri/src", ".rs")))
  for (const m of readFileSync(file, "utf8").matchAll(/\bhint\(\s*"((?:[^"\\]|\\.)*)"/gs)) wanted.set(m[1].replace(/\\"/g, '"'), file);
for (const file of files("src", ".tsx").concat(files("src", ".ts")).filter((f) => !f.includes("i18n")))
  for (const m of readFileSync(file, "utf8").matchAll(/\bt\(\s*"((?:[^"\\]|\\.)*)"|<T\s+text="([^"]*)"/g)) wanted.set(m[1] ?? m[2], file);

const missing = [...wanted].filter(([text]) => !keys.has(text));
for (const [text, file] of missing) console.log(`${file}: ${text}`);
console.log(missing.length ? `${missing.length} text(s) without German` : `all ${wanted.size} texts translated`);
process.exit(missing.length ? 1 : 0);
