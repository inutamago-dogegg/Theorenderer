// 画面の試験が target/screens に残した写真のうち、文書から見せている物だけを docs/images に写す。
// 使い方: cargo test -p theorenderer の後に node tests/doc-images.mjs
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, readFileSync } from "node:fs";
import { dirname, join, normalize } from "node:path";

const git = (...args) =>
  execFileSync("git", args, { encoding: "utf8" }).split("\n").filter(Boolean);
const shown = new Set();
for (const file of git("ls-files", "*.md")) {
  if (!existsSync(file)) continue;
  for (const [, link] of readFileSync(file, "utf8").matchAll(/\]\(([^)#\s]+\.png)/g)) {
    shown.add(normalize(join(dirname(file), link)).replaceAll("\\", "/"));
  }
}
let copied = 0;
for (const image of shown) {
  const shot = image.replace("docs/images/", "target/screens/");
  if (shot !== image && existsSync(shot)) {
    copyFileSync(shot, image);
    copied += 1;
  }
}
const unused = git("ls-files", "docs/images").filter(
  (file) => file.endsWith(".png") && existsSync(file) && !shown.has(file),
);
console.log(`文書の写真を${copied}枚写しました`);
if (unused.length) {
  console.log(`どの文書からも見せていない写真:\n${unused.join("\n")}`);
  process.exitCode = 1;
}
