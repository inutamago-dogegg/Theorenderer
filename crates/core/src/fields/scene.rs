use super::*;
pub(super) fn fields(m: &mut Fields) {
    for k in [
        Stage, Object, Camera, Light, Sky, Material, Binding, Effect, EffectUse, Paint, Cell, Node,
        Graph, Asset, Reference, Variant,
    ] {
        add(m, [text(k, "name", "名前")])
    }
    for k in [Object, Camera, Light] {
        for (n, l, u, v) in [
            ("position.x", "左右", "m", 0.),
            ("position.y", "高さ", "m", 0.),
            ("position.z", "奥行き", "m", 0.),
            ("rotation.x", "回転 X", "度", 0.),
            ("rotation.y", "回転 Y", "度", 0.),
            ("rotation.z", "回転 Z", "度", 0.),
            ("scale.x", "倍率 X", "倍", 1.),
            ("scale.y", "倍率 Y", "倍", 1.),
            ("scale.z", "倍率 Z", "倍", 1.),
        ] {
            add(m, [num(k, n, l, u, v)])
        }
    }
    for k in [Material, Binding] {
        add(
            m,
            [
                color(k, "color", "色"),
                num(k, "roughness", "粗さ", "比率", 0.5).range(0., 1.),
                num(k, "metallic", "金属度", "比率", 0.).range(0., 1.),
                num(k, "emission", "発光", "倍", 0.),
                link(k, "image", "画像", Asset),
                link(k, "normalImage", "法線の画像", Asset),
                link(k, "metallicRoughnessImage", "金属度と粗さの画像", Asset),
                link(k, "emissiveImage", "発光の画像", Asset),
                link(k, "occlusionImage", "陰影の画像", Asset),
                field(
                    k,
                    "shading",
                    "面の見せ方",
                    Type::Choice(&["smooth", "flat"]),
                )
                .default_value(Value::Choice("smooth".into())),
                num(k, "repeat.x", "横の繰り返し", "倍", 1.),
                num(k, "repeat.y", "縦の繰り返し", "倍", 1.),
                num(k, "offset.x", "画像の左右", "", 0.),
                num(k, "offset.y", "画像の上下", "", 0.),
                link(k, "graph", "計算", Graph),
            ],
        )
    }
    add(
        m,
        [
            field(
                Stage,
                "toneMap",
                "明るい部分",
                Type::Choice(&["linear", "smooth"]),
            )
            .default_value(Value::Choice("linear".into())),
            num(Light, "angle", "照らす角度", "度", 45.).range(1., 175.),
            num(Light, "softness", "影の柔らかさ", "", 1.).range(0., 4.),
            flag(Light, "visible", "表示", true).animated(),
            num(Object, "motionClip", "動きの番号", "", 0.).range(0., 1000000.),
            num(Object, "motionHold", "止めたポーズ", "秒", -1.),
            num(Object, "motionStart", "動きの開始", "秒", 0.),
            flag(Object, "useMorph", "形の変化を使う", false),
            num(Object, "cornerRadius", "角の丸み", "%", 0.).range(0., 50.),
            num(Object, "detail", "細部の量", "倍", 1.).range(0.1, 2.),
            flag(Object, "duotone", "枠の中を二色にする", false),
            color(Object, "dark", "暗い色"),
            color(Object, "bright", "明るい色"),
            flag(Stage, "clearSky", "空を透明にする", false),
            flag(Stage, "illustrated", "絵のような陰影", false),
            link(Stage, "camera", "完成画面のカメラ", Camera),
            link(Stage, "sky", "空", Sky),
            field(Stage, "exportRange", "書き出す範囲", Type::Vec2),
            field(Stage, "duration", "長さ", Type::Time),
            text(Stage, "markers", "時間の印"),
            link(Object, "parent", "親", Object),
            flag(Object, "visible", "表示", true).animated(),
            flag(Object, "fixed", "固定", false),
            field(
                Object,
                "shape",
                "形",
                Type::Choice(&[
                    "group", "sphere", "box", "plane", "cylinder", "cone", "torus", "glb", "coast",
                ]),
            )
            .default_value(Value::Choice("group".into()))
            .animated(),
            field(Object, "size", "寸法", Type::Vec3).animated(),
            text(Object, "part", "部品").animated(),
            link(Object, "model", "モデル", Asset),
            link(Binding, "object", "物体", Object),
            link(Binding, "material", "材質", Material),
            text(Binding, "slot", "割り当て先"),
            flag(Binding, "detached", "退避", false),
            field(
                Camera,
                "projection",
                "投影",
                Type::Choice(&["perspective", "orthographic"]),
            )
            .default_value(Value::Choice("perspective".into())),
            num(Camera, "fov", "画角", "度", 45.).range(f64::from_bits(1), 180f64.next_down()),
            num(Camera, "width", "幅", "m", 10.),
            num(Camera, "near", "手前", "m", 0.01),
            num(Camera, "far", "奥", "m", 1000.),
            field(
                Light,
                "type",
                "種類",
                Type::Choice(&["point", "directional", "spot"]),
            ),
            color(Light, "color", "色"),
            num(Light, "intensity", "強さ", "倍", 1.),
            num(Light, "range", "距離", "m", 10.),
            flag(Light, "shadow", "影", true),
            color(Sky, "top", "天頂の色"),
            color(Sky, "ambient", "環境光"),
            num(Sky, "fog", "霧の濃さ", "1/m", 0.),
            color(Sky, "horizon", "地平の色"),
            link(Sky, "image", "環境画像", Asset),
            num(Sky, "rotation", "回転", "度", 0.),
            num(Sky, "brightness", "明るさ", "倍", 1.),
        ],
    )
}
