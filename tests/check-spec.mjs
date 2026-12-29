import {readFileSync, readdirSync, existsSync} from "node:fs";
import {dirname, join} from "node:path";

const read = file => readFileSync(file, "utf8");
const files = ["README.md", "tests/ACCEPTANCE.md",
  ...readdirSync("docs", {recursive:true}).filter(f => f.endsWith(".md")).map(f => join("docs", f))];
const errors = [];
const owners = new Map();
const refs = new Set();
const slug = title => title.trim().toLowerCase().replace(/[^\p{L}\p{M}\p{N}_ -]/gu, "").replaceAll(" ", "-");
for (const file of files) {
  const body = read(file).replace(/```[^]*?```/g, "");
  for (const [id] of body.matchAll(/(?<![a-zA-Z0-9])D\d{2,}(?![a-zA-Z0-9])/g)) refs.add(id);
  for (const [, id] of body.matchAll(/^\| *(D\d+)\b/gm)) {
    if (owners.has(id)) errors.push(id + " が重複 " + owners.get(id) + " " + file);
    owners.set(id, file);
  }
  for (const [,raw] of body.matchAll(/\]\(([^)\s]+)\)/g)) {
    if (/^[a-z]+:/i.test(raw)) continue;
    const [path, anchor] = decodeURIComponent(raw).split("#");
    const target = path ? join(dirname(file), path) : file;
    if (!existsSync(target)) errors.push(file + " → " + raw);
    else if (anchor && target.endsWith(".md")) {
      const text = read(target);
      if (!text.includes('id="' + anchor + '"') &&
          ![...text.matchAll(/^#+ +(.+)$/gm)].some(m => slug(m[1]) === anchor))
        errors.push(file + " → " + raw);
    }
  }
}
for (const [id, file, marker] of [
  ["D46","UX","## D46　"], ["D72","Motion","## 3　データの構造　D72"],
  ["D84","Core","**D84 仮採用**"], ["D85","Walkthrough","（D85、提案）"]
]) {
  if (owners.has(id) || read("docs/Theorenderer-" + file + ".md").split(marker).length !== 2) errors.push(id + " の判断を確認してください");
  else owners.set(id, file);
}
for (let n = 1; n <= 88; n++) {
  if (n < 75 || n > 79) refs.add("D" + String(n).padStart(2, "0"));
}
for (const id of refs) if (!owners.has(id)) errors.push(id + " の判断がありません");
const list = read("docs/Theorenderer-Feature-List.md");
const ids = [...list.matchAll(/^\| (\d+) \| [^|\n]+ \| (?:出来る|一部|まだ)[^|\n]* \| [^|\n]+ \| [^|\n]+ \|$/gm)];
if (ids.length !== 132 || ids.some((m,i) => Number(m[1]) !== i+1) ||
    list.match(/^\|/gm)?.length !== ids.length + 2) errors.push("機能一覧の番号、列、表の数を確認してください");
const open = [...list.matchAll(/^\| (\d+) \| [^|\n]+ \| (?:一部|まだ)/gm)].map(m => m[1]).sort();
const left = [...read("docs/Theorenderer-Remaining.md").matchAll(/^\| (\d+) \|/gm)].map(m => m[1]).sort();
if (open.join() !== left.join()) errors.push("機能一覧と「残っていること」の番号が違います");
if (errors.length) {
  console.error(errors.join("\n"));
  process.exitCode = 1;
} else console.log(files.length + "文書、" + owners.size + "件の判断、" + ids.length + "項目を確認しました");
