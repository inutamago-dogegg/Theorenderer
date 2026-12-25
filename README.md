# Theorenderer

映像と絵を作るアプリです。

## 配布版

`crates/app/Cargo.toml` の `version` を上げてmainに入れると、GitHubがWindowsの配布版を作り、Releasesに出します。MacとLinuxは、描画が動くようになってから `.github/workflows/release.yml` に足します。番号の付け方は、1.0.0までは次のとおりです。

- 直しだけのときは末尾を上げる(0.1.0 → 0.1.1)
- 機能を足したときや操作が変わったときは真ん中を上げる(0.1.1 → 0.2.0)
- 1.0.0は、正式版と呼べるとどぐえぐさんが認めたときに付ける
