use super::*;
mod sparks;
pub(super) fn fields(m: &mut Fields) {
    sparks::register(m);
    add(
        m,
        [
            text(Layer, "name", "名前"),
            flag(Layer, "visible", "表示", true).animated(),
            flag(Layer, "fixed", "固定", false),
            num(Layer, "opacity", "不透明度", "0〜255（表示は%）", 255.).range(0., 255.),
            field(
                Layer,
                "blend",
                "合成方法",
                Type::Choice(&["Normal", "Add", "Multiply", "Screen", "Overlay"]),
            ),
            link(Layer, "parent", "フォルダ", Layer),
            link(Layer, "mask", "マスク", Layer),
            flag(Layer, "mask_off", "マスクを切る", false),
            flag(Layer, "clip", "下のレイヤーでクリッピング", false),
            flag(Layer, "protect_alpha", "透明部分を保護", false),
            link(Layer, "follow", "追従先", Object),
            link(Layer, "part_layer", "描く部品", Layer),
            text(Layer, "mechanism", "動く部品"),
            num(Layer, "opening", "開度", "%", 0.)
                .range(0., 100.)
                .animated(),
            flag(Layer, "spill", "はみ出し可", false),
            field(Paint, "view", "描いた向き", Type::Points),
            field(Paint, "faceLines", "面に描いた線", Type::Points),
            field(Paint, "origin", "描き始め", Type::Vec2),
            field(Paint, "placed", "付け直した位置", Type::Vec2),
            field(Paint, "pin", "目印の位置", Type::Vec3),
            field(Layer, "resolution", "解像度", Type::Vec2),
            field(Layer, "grid", "変形", Type::Grid),
            field(Layer, "palette", "配色", Type::Palette),
            field(Layer, "frames", "連番", Type::Frames),
            text(Layer, "text", "文字").animated(),
            text(Layer, "typesetting", "文字組み"),
            text(Layer, "font", "書体"),
            text(Layer, "align", "揃え方"),
            text(Layer, "ruby", "ふりがな"),
            flag(Layer, "vertical", "縦書き", false),
            flag(Layer, "bold", "太字", false),
            flag(Layer, "shadow", "影", false),
            flag(Layer, "accent_bold", "範囲の太字", false),
            color(Layer, "accent_color", "範囲の色"),
            field(Layer, "accent_range", "文字の範囲", Type::Vec2),
            field(Layer, "pin_base", "配置時の画面", Type::Vec2),
            field(Layer, "pin", "留める位置", Type::Vec2),
            num(Layer, "leading", "行間", "px", 6.),
            num(Layer, "shift", "上下のずらし", "px", 0.),
            num(Layer, "tracking", "字間", "px", 0.),
            num(Layer, "lightness", "明るさ", "", 0.),
            num(Layer, "saturation", "鮮やかさ", "倍", 1.),
            text(Layer, "shape", "形"),
            text(Layer, "drawing_group", "複製のつながり"),
            num(Layer, "size", "文字サイズ", "px", 12.),
            num(Layer, "radius", "角丸", "px", 0.),
            num(Layer, "stroke", "線幅", "px", 1.),
            color(Layer, "color", "色"),
            color(Layer, "outline", "枠の色"),
            link(Layer, "image", "画像", Asset).animated(),
            field(Layer, "crop", "切り抜き", Type::Points),
            text(Layer, "filter", "補間"),
            link(Paint, "object", "物体", Object),
            link(Paint, "layer", "描く層", Layer),
            link(Paint, "cell", "セル", Cell),
            link(Paint, "mask", "マスク", Layer),
            link(Cell, "drawing", "絵", Layer),
            flag(Paint, "inside", "輪郭の内側", true),
            flag(Paint, "detached", "退避", false),
            field(
                Paint,
                "space",
                "座標",
                Type::Choice(&["local", "projection", "uv"]),
            ),
            field(
                Paint,
                "channel",
                "描く先",
                Type::Choice(&["base", "final", "roughness", "emission", "normal"]),
            ),
            text(Paint, "part", "部品"),
        ],
    );
    for n in ["position.x", "position.y", "width", "height"] {
        add(
            m,
            [num(
                Layer,
                n,
                match n {
                    "position.x" => "左右",
                    "position.y" => "上下",
                    "width" => "幅",
                    _ => "高さ",
                },
                "px",
                0.,
            )],
        )
    }
    add(
        m,
        [
            num(Layer, "rotation", "回転", "度", 0.),
            num(Layer, "scale.x", "横倍率", "倍", 1.),
            num(Layer, "scale.y", "縦倍率", "倍", 1.),
        ],
    );
}
