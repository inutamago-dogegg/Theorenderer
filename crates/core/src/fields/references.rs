use super::*;
pub(super) fn fields(m: &mut Fields) {
    add(
        m,
        [
            field(Asset, "content", "素材", Type::Blob),
            field(
                Asset,
                "type",
                "種類",
                Type::Choice(&["image", "video", "glb"]),
            ),
            text(Asset, "source", "出典"),
            text(Asset, "settings", "読み込み設定"),
            field(Asset, "bytes", "大きさ", Type::Int),
            link(Reference, "asset", "素材", Asset),
            text(Reference, "author", "作者"),
            text(Reference, "source", "取得元"),
            text(Reference, "version", "版"),
            link(Note, "reference", "資料", Reference),
            text(Note, "version", "版"),
            text(Note, "category", "分類"),
            text(Note, "memo", "メモ"),
            color(Note, "color", "採った色"),
            field(Note, "region", "範囲", Type::Points),
            text(Note, "hypothesis", "推定"),
            link(Measurement, "reference", "資料", Reference),
            text(Measurement, "version", "版"),
            field(Measurement, "region", "範囲", Type::Points),
            text(Measurement, "method", "測り方"),
            text(Measurement, "unit", "単位"),
            num(Measurement, "result", "結果", "", 0.),
        ],
    )
}
