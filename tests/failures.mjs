// 試験の記録から、落ちた試験と理由を GitHub の注釈に出す。ログインなしで、枝の結果の頁と API から読める。
// 使い方: node tests/failures.mjs <記録> …
import { existsSync, readFileSync } from "node:fs";

const found = [];
for (const file of process.argv.slice(2)) {
  if (!existsSync(file)) continue;
  const lines = readFileSync(file, "utf8").replace(/\x1b\[[0-9;]*m/g, "").split(/\r?\n/);
  lines.forEach((line, i) => {
    if (/^thread '.*panicked at/.test(line) || /^error(\[E\d+\])?:/.test(line)) found.push(lines.slice(i, i + 8).join("\n"));
    else if (/^test .* \.\.\. FAILED$/.test(line)) found.push(line);
  });
}
const escape = (s) => s.replaceAll("%", "%25").replaceAll("\r", "%0D").replaceAll("\n", "%0A");
// 一段階で残る注釈は10件まで。まとめて長さも抑える。
const all = [...new Set(found)];
const size = Math.max(1, Math.ceil(all.length / 9));
for (let i = 0; i < all.length; i += size)
  console.log(`::error title=落ちた試験::${escape(all.slice(i, i + size).join("\n---\n").slice(0, 3500))}`);
