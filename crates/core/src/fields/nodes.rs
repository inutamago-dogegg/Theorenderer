use super::*;
pub(super) fn fields(m: &mut Fields) {
    for k in [Effect, EffectUse] {
        add(
            m,
            [
                num(k, "strength", "強さ", "比率", 1.),
                color(k, "color", "色"),
            ],
        )
    }
    add(
        m,
        [
            text(Effect, "type", "種類"),
            link(Effect, "graph", "計算", Graph),
            text(Effect, "source", "関数"),
            num(EffectUse, "brightness", "明るさ", "%", 0.).range(-100., 100.),
            num(EffectUse, "contrast", "コントラスト", "%", 0.).range(-100., 100.),
            num(EffectUse, "hue", "色相", "度", 0.).range(-180., 180.),
            num(EffectUse, "saturation", "鮮やかさ", "%", 0.).range(-100., 100.),
            num(EffectUse, "temperature", "色温度", "%", 0.).range(-100., 100.),
            num(EffectUse, "spread", "広がり", "px", 12.).range(1., 128.),
            num(EffectUse, "paintX", "入力 x", "", 0.),
            num(EffectUse, "paintU", "点 X", "", 0.5),
            num(EffectUse, "paintV", "点 Y", "", 0.5),
            link(EffectUse, "effect", "効果", Effect),
            link(EffectUse, "object", "物体", Object),
            link(EffectUse, "layer", "レイヤー", Layer),
            link(EffectUse, "mask", "マスク", Layer),
            flag(EffectUse, "enabled", "有効", true),
            field(
                EffectUse,
                "phase",
                "段階",
                Type::Choice(&["shape", "surface", "image"]),
            ),
            field(
                Graph,
                "purpose",
                "用途",
                Type::Choice(&["motion", "geometry", "material", "composite"]),
            ),
            link(Node, "graph", "計算", Graph),
            field(
                Node,
                "op",
                "計算方法",
                Type::Choice(&[
                    "array",
                    "adjust",
                    "spring",
                    "flow",
                    "hlsl",
                    "constant",
                    "time",
                    "add",
                    "multiply",
                    "wave",
                    "noise",
                    "color",
                    "base",
                    "subtract",
                    "divide",
                    "range",
                    "curve",
                    "if",
                    "mix",
                    "gradient",
                    "cycle",
                    "coordinate",
                    "gray",
                    "brightness",
                ]),
            ),
            field(Node, "target", "元の値", Type::Address),
            field(
                Node,
                "purpose",
                "用途",
                Type::Choice(&["motion", "geometry", "material", "composite"]),
            ),
            text(Node, "source", "関数"),
            link(Object, "pattern", "並べ方", Node),
            link(Layer, "pattern", "並べ方", Node),
            field(
                Node,
                "textUnit",
                "文字のまとまり",
                Type::Choice(&["repeat", "letter", "word", "line"]),
            ),
            link(Node, "textPath", "描いた線", Layer),
            text(Node, "textLine", "線の番号"),
            field(
                Node,
                "textOrder",
                "始まる順",
                Type::Choice(&["forward", "reverse", "center", "random"]),
            ),
            num(Node, "textDelay", "始まりの差", "秒", 0.).range(0., 3600.),
            num(Node, "textStart", "動き始め", "秒", 0.).range(0., 36000.),
            num(Node, "textDuration", "動く時間", "秒", 1.).range(0.001, 3600.),
            num(Node, "textX", "初めの左右", "px", 0.).range(-100000., 100000.),
            num(Node, "textY", "初めの上下", "px", 0.).range(-100000., 100000.),
            num(Node, "textScale", "初めの大きさ", "%", 100.).range(0., 1000.),
            num(Node, "textTurn", "初めの回転", "度", 0.).range(-36000., 36000.),
            num(Node, "textAlpha", "初めの不透明度", "%", 100.).range(0., 100.),
            flag(Node, "textTint", "初めの色を変える", false),
            color(Node, "textColor", "初めの色"),
            field(
                Node,
                "layout",
                "並べ方",
                Type::Choice(&["curve", "grid", "circle", "surface"]),
            ),
            text(Node, "pickedFaces", "選んだ面"),
            num(Node, "faceDepth", "押し出す長さ", "m", 0.).range(-10000., 10000.),
            link(Node, "operand", "相手の形", Object),
            field(
                Node,
                "combine",
                "形の足し引き",
                Type::Choice(&["none", "union", "cut", "common"]),
            ),
            flag(Node, "wholeSurface", "立体全体", false),
            num(Node, "sizeVariation", "大きさのばらつき", "%", 0.).range(0., 100.),
            link(Node, "scatterFace", "ばらまく面", Object),
            field(Node, "element", "直す一本", Type::Element),
            field(Node, "first", "先頭", Type::Int).default_value(Value::Int(0)),
            num(Node, "copies", "数", "個", 6.).range(1., 10000.),
            num(Node, "spacing", "間隔", "", 1.).range(0.001, 100000.),
            num(Node, "columns", "列数", "列", 3.).range(1., 10000.),
            num(Node, "bend", "曲がり", "度", 10.).range(-180., 180.),
            num(Node, "turn", "向き", "度", 0.),
            num(Node, "spread", "位置のずれ", "", 0.).range(0., 10000.),
            flag(Node, "followPath", "向きを道に沿わせる", false).animated(),
            flag(Node, "tinted", "色を変える", false).animated(),
            num(Node, "shiftX", "左右", "", 0.),
            num(Node, "copyTurn", "向き", "度", 0.).range(-36000., 36000.),
            num(Node, "copyScale", "大きさ", "%", 100.).range(0., 1000.),
            num(Node, "copyAlpha", "濃さ", "%", 100.).range(0., 100.),
            num(Node, "copyDelay", "時間のずれ", "秒", 0.).range(-3600., 3600.),
            text(Node, "copyName", "値の名前"),
            num(Node, "copyValue", "複製ごとの値", "", 0.),
            num(Node, "shiftY", "奥行き", "", 0.),
            num(Node, "lift", "高さ", "", 0.),
            field(
                Node,
                "form",
                "形の作り方",
                Type::Choice(&[
                    "tube", "extrude", "lathe", "branch", "lamp", "original", "face", "solid",
                ]),
            ),
            link(Node, "outlineLayer", "輪郭の層", Layer),
            text(Node, "outlineLine", "輪郭の線"),
            field(Node, "outlinePoints", "輪郭の点", Type::Points),
            num(Node, "sides", "断面の辺", "辺", 12.).range(3., 64.),
            num(Node, "branches", "枝の数", "本", 3.).range(1., 32.),
            num(Node, "thickness", "半径", "m", 0.12).range(0.001, 100.),
            num(Node, "length", "長さ", "m", 1.5).range(0.001, 100.),
            field(Node, "seed", "乱数の種", Type::Int).default_value(Value::Int(0)),
            num(Node, "input", "入力", "", 0.),
            num(Node, "other", "二つ目の値", "", 0.),
            num(Node, "x", "横位置", "", 0.),
            num(Node, "y", "縦位置", "", 0.),
            field(Node, "bake", "固定した動き", Type::Points),
            field(Node, "fixedRange", "固定した区間", Type::Points),
            text(Node, "fixedSource", "固定したときの計算"),
            Field {
                wire: false,
                correction: false,
                ..num(Node, "fixedValue", "固定した位置", "", 0.)
            },
            field(Node, "previousBake", "前の動き", Type::Points),
            text(Node, "note", "注釈"),
            text(Node, "watchedPorts", "留めた口"),
            flag(Wire, "watchedInput", "入力を留める", false),
            text(Node, "shelfControls", "棚の設定"),
            num(Node, "clock", "時間", "秒", 0.),
            num(Node, "offset", "中心", "", 0.),
            num(Node, "speed", "速さ", "", 1.),
            num(Node, "low", "入力の下限", "", -1.),
            num(Node, "high", "入力の上限", "", 1.),
            num(Node, "min", "出力の下限", "", 0.),
            num(Node, "max", "出力の上限", "", 100.),
            num(Node, "ratio", "割合", "", 0.5),
            color(Node, "end", "終わりの色"),
            num(Node, "period", "周期", "秒", 1.),
            num(Node, "phase", "位相", "度", 0.),
            color(Node, "color", "色"),
            num(Node, "out", "出力", "", 0.),
            field(Wire, "from", "出力先", Type::Address),
            field(Wire, "to", "入力先", Type::Address),
        ],
    )
}

impl Project {
    pub fn fade_alpha(&self, f: &crate::Frame, layer: Option<crate::Id>) -> f64 {
        self.items(Kind::EffectUse)
            .filter(|i| {
                i.stage == Some(f.stage)
                    && i.link("layer") == layer
                    && i.link("object").is_none()
                    && i.link("effect")
                        .and_then(|id| self.item(id).ok())
                        .is_some_and(
                            |e| matches!(e.values.get("type"),Some(Value::Text(t)) if t=="fade"),
                        )
                    && f.values
                        .get(&i.id.at("enabled"))
                        .is_some_and(|v| v.value == Value::Bool(true))
            })
            .filter_map(|i| f.values.get(&i.id.at("strength"))?.value.number().ok())
            .map(|n| 1. - n.clamp(0., 1.))
            .product()
    }
}
