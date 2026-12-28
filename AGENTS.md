# Theorenderer

映像と絵を作るデスクトップアプリ。3D空間、画面内の描画、独立した2D作品を同じ作品形式で扱う。製品版はP0([Theorenderer-P0.md](docs/Theorenderer-P0.md))から作り始めた。

## 軸

本人が、まだ形のない一枚の動く絵を、見て、変えて、比べながら、自分で心から良いと思える所まで進められるようにする。機能、画面、文言はすべて [Theorenderer-Purpose.md](docs/Theorenderer-Purpose.md) から考える。

## 読む順番

0. [Theorenderer-Full-Plan.md](docs/Theorenderer-Full-Plan.md)　いま進めている計画。機能をそろえる順番と、機能どうしのつなぎ目
1. [Theorenderer-Implementation.md](docs/Theorenderer-Implementation.md)　仕様が重なるときの優先順、P0〜P5の開発順と完了条件
2. [Theorenderer-UX.md](docs/Theorenderer-UX.md)　画面と操作。D42〜D49、D86〜D88は確定。D24、D65、D70、D80、D82、D83は担当が決めた細部。D62〜D64、D66〜D69、D71の規則は第5節。配置の案は [Theorenderer-Layout.md](docs/Theorenderer-Layout.md)
3. [Theorenderer-Drawing.md](docs/Theorenderer-Drawing.md)、[Theorenderer-Architecture.md](docs/Theorenderer-Architecture.md)、[Theorenderer-AI-and-Project-Format.md](docs/Theorenderer-AI-and-Project-Format.md)
4. [Theorenderer-Motion.md](docs/Theorenderer-Motion.md)　動きのつけ方と内部データ。D72は仮採用、D73は確定、D74は確定
5. 必要に応じて [棚の連番画像の保存形式](docs/tasks/theocore-5-shelf-format.md)、[資料の曲を聴く部品](docs/tasks/song-parts.md) など `docs/` の残り

## 進め方

- 開発の手順は [requirements-first](.claude/skills/requirements-first/SKILL.md)、判断の記録やCodexへの依頼などの共通の決まりは [theo-workflow](.claude/skills/theo-workflow/SKILL.md) に従う。作業の前に両方を読む。
- 作れる物や作る体験が変わる判断は、どぐえぐさんが決める。ボタンの場所、手順、文言などの細部は担当が決める。未決のものは文書に「提案」として書きため、まとめて聞く。
- 決定は該当する文書に反映し、D番号を維持する。確定と提案を区別する。
- 要件、設計、調査の文書は `docs/`、操作モックは `mocks/` に置く。
- 文書と画面の文言は日本語で書く。製品はWindows、Mac、Linuxで動かす(D34を2026-12-25に変更)。

## 試作の扱い

`mocks/` のHTMLは操作の見本。Start-Theorenderer.cmdはNode.jsとログイン済みのCodex CLIを使う。Theorenderer-Studio.zipは配布時点の古い写しで、最新は同じフォルダのHTMLとcjs。
