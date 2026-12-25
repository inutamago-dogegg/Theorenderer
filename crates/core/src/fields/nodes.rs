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
                    "constant", "time", "add", "multiply", "wave", "noise", "color", "base",
                ]),
            ),
            field(Node, "target", "元の値", Type::Address),
            text(Node, "source", "関数"),
            field(Node, "seed", "乱数の種", Type::Int).default_value(Value::Int(0)),
            num(Node, "input", "入力", "", 0.),
            num(Node, "other", "右", "", 0.),
            num(Node, "period", "周期", "秒", 1.),
            num(Node, "phase", "位相", "度", 0.),
            color(Node, "color", "色"),
            num(Node, "out", "出力", "", 0.),
            field(Wire, "from", "出力先", Type::Address),
            field(Wire, "to", "入力先", Type::Address),
        ],
    )
}
