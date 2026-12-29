use super::*;
pub const CATEGORIES: [&str; 8] = [
    "配色",
    "光",
    "形",
    "構図",
    "質感",
    "動き",
    "モチーフ",
    "その他",
];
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
            text(Reference, "path", "元の場所"),
            field(
                Reference,
                "type",
                "種類",
                Type::Choice(&["image", "video", "sequence", "gif", "web"]),
            ),
            field(Reference, "order", "並び順", Type::Int),
            field(Reference, "fps", "毎秒のコマ数", Type::Number)
                .range(f64::MIN_POSITIVE, f64::MAX),
            field(Reference, "frames", "写した連番", Type::List(Asset)),
            text(Reference, "preference", "自分の好み"),
            text(Reference, "fit", "今回の作品との相性"),
            text(Reference, "readability", "見やすさ"),
            text(Reference, "author", "作者"),
            text(Reference, "source", "取得元"),
            text(Reference, "insight", "どこが効くか"),
            text(Reference, "version", "版"),
            link(Note, "reference", "資料", Reference),
            text(Note, "version", "版"),
            text(Note, "category", "分類"),
            field(Note, "related", "つながり", Type::List(Note)),
            text(Note, "memo", "自分の言葉"),
            color(Note, "color", "採った色"),
            field(Note, "region", "範囲", Type::Points),
            text(Note, "hypothesis", "AIの読み取り"),
            link(Measurement, "note", "囲み", Note),
            text(Measurement, "summary", "結果の要約"),
            link(Measurement, "reference", "資料", Reference),
            text(Measurement, "version", "版"),
            field(Measurement, "region", "範囲", Type::Points),
            text(Measurement, "method", "測り方"),
            text(Measurement, "unit", "単位"),
            num(Measurement, "result", "結果", "", 0.),
        ],
    );
    for kind in [Note, Measurement] {
        add(
            m,
            [field(
                kind,
                "shape",
                "囲み方",
                Type::Choice(&["rectangle", "freehand"]),
            )],
        );
    }
}
