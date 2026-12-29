## F0　絵や動きを保って案の一部を採る

番号ごとの失敗条件は [核の試験一覧](../../docs/Theorenderer-Core.md)。以下の実装と試験は `crates/core/src/` 内。

| 番号 | 実装 | 確認した範囲 |
|---|---|---|
| T01〜T03 | model、fields、validate | f0.rs で2キャンバス、入れ子の層、筆圧、素材、共有と上書き、住所の型・単位・範囲を検査 |
| T04〜T07 | eval、time、edit、stroke | f0.rs で線、キー、補正を外す順、記録終了、輪、参照切れ、一筆と列の取り消しを検査 |
| T08〜T10 | variant、eval/plan | f0/compare.rs で固定の依頼列、一部採用、競合、権限、試写の順序と再読込を検査 |
| T11〜T12 | storage、storage/guard、storage/parts | f0/disk.rs で版1の保存版、続き、復元前、D84、未知の項目・操作と版を検査 |
| T13〜T15 | storage/publish、writer、tiles、parts | f0/disk.rs と tests.rs で各8段階の中断、外部変更、別の場所へのコピー、4Kの一筆を検査 |
| T17 | eval、performance.rs | 1,000個のうち1個を変更。全再計算と結果を照合し、住所・補間・変換の回数で判定 |

T16の欄の登録は次回。今回の画面試験はP0の操作と再開、PNGの一致まで。
