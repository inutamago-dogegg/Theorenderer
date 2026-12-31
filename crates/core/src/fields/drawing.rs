use super::*;
mod sparks;
pub(super) fn fields(m: &mut Fields) {
    sparks::register(m);
    add(
        m,
        [
            field(Layer, "gradient_circle", "円", Type::Bool),
            field(Layer, "gradient_start", "始点", Type::Vec2).animated(),
            field(Layer, "gradient_end", "終点", Type::Vec2).animated(),
        ],
    );
    for (i, (enabled, color, pos)) in crate::gradient::STOPS.into_iter().enumerate() {
        let mut position = field(
            Layer,
            pos,
            [
                "位置1", "位置2", "位置3", "位置4", "位置5", "位置6", "位置7", "位置8",
            ][i],
            Type::Number,
        )
        .range(0., 100.)
        .animated();
        position.unit = "%";
        add(
            m,
            [
                field(Layer, enabled, "色を使う", Type::Bool),
                field(
                    Layer,
                    color,
                    ["色1", "色2", "色3", "色4", "色5", "色6", "色7", "色8"][i],
                    Type::Color,
                )
                .animated(),
                position,
            ],
        );
    }
    add(
        m,
        [
            field(Layer, "panel_kind", "画面の部品", Type::Text),
            field(Layer, "panel_part", "部分", Type::Text),
            field(Layer, "panel_value", "値", Type::Number).animated(),
            field(Layer, "panel_max", "最大値", Type::Number)
                .range(1., 1e12)
                .animated(),
            field(Layer, "panel_ticks", "目盛りの数", Type::Int).range(1., 256.),
            field(Layer, "panel_digits", "桁数", Type::Int).range(1., 16.),
            field(Layer, "panel_prefix", "前の字", Type::Text),
            field(Layer, "panel_unit", "単位", Type::Text),
            field(Layer, "panel_suffix", "後ろの字", Type::Text),
            field(Layer, "panel_fill", "中身の絵", Type::Ref(Layer)),
            field(Layer, "panel_border", "枠の絵", Type::Ref(Layer)),
            text(Layer, "name", "名前"),
            flag(Layer, "visible", "表示", true).animated(),
            flag(Layer, "fixed", "固定", false),
            flag(Layer, "mirror_x", "左右を反転", false).animated(),
            flag(Layer, "mirror_y", "上下を反転", false).animated(),
            flag(Layer, "holdLast", "最後の絵で止める", true),
            num(Layer, "opacity", "不透明度", "0〜255（表示は%）", 255.).range(0., 255.),
            field(
                Layer,
                "blend",
                "合成方法",
                Type::Choice(&["Normal", "Add", "Multiply", "Screen", "Overlay"]),
            ),
            link(Layer, "parent", "フォルダ", Layer),
            link(Layer, "mask", "マスク", Layer),
            flag(Layer, "mask_off", "マスクを無効にする", false),
            flag(Layer, "clip", "下のレイヤーでクリッピング", false),
            flag(Layer, "protect_alpha", "透明部分を保護", false),
            link(Layer, "follow", "追従先", Object),
            field(Layer, "followPoint", "物の上の点", Type::Vec3),
            field(Layer, "followView", "付けた時の視点", Type::Points),
            field(Layer, "followOrigin", "絵の支点", Type::Vec2),
            field(
                Layer,
                "followFacing",
                "向き",
                Type::Choice(&["screen", "camera", "board"]),
            ),
            flag(Layer, "followHide", "物の後ろに隠れる", false),
            flag(Layer, "followEdge", "端に止まる", false),
            field(Layer, "followRest", "外した位置", Type::Points),
            link(Layer, "part_layer", "描く部品", Layer),
            text(Layer, "mechanism", "動く部品"),
            num(Layer, "opening", "開度", "%", 0.)
                .range(0., 100.)
                .animated(),
            flag(Layer, "spill", "部品の外にも描く", false),
            field(Paint, "view", "描いた向き", Type::Points),
            field(Paint, "faceLines", "面に描いた線", Type::Points),
            field(Paint, "origin", "描き始め", Type::Vec2),
            field(Paint, "placed", "付け直した位置", Type::Vec2),
            field(Paint, "pin", "目印の位置", Type::Vec3),
            field(Layer, "resolution", "解像度", Type::Vec2),
            field(Layer, "grid", "変形", Type::Grid),
            field(Layer, "palette", "配色", Type::Palette),
            field(Layer, "frames", "連番", Type::Frames),
            field(
                Layer,
                "reel",
                "描いた絵の進み方",
                Type::Choice(&["repeat", "once"]),
            ),
            num(Layer, "frame_rate", "速さ", "倍", 1.),
            num(Layer, "frame_offset", "開始位置", "秒", 0.),
            field(Layer, "frame_size", "コマの大きさ", Type::Vec2),
            field(Layer, "frame_cuts", "取り出したコマ", Type::Points),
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
            link(Layer, "svg_source", "元のSVG", Asset),
            field(Layer, "crop", "切り抜き", Type::Points),
            text(Layer, "filter", "補間"),
            link(Paint, "object", "物体", Object),
            link(Paint, "layer", "描くレイヤー", Layer),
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
