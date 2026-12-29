use super::*;
pub(super) fn fields(m: &mut Fields) {
    for k in [Layer, Object] {
        add(m, [text(k, "motion.poses", "ポーズの控え")]);
        for (name, label, v) in [
            ("motion.x", "動きの左右", 0.),
            ("motion.y", "動きの上下", 0.),
            ("motion.z", "動きの奥行き", 0.),
            ("motion.size", "動きの大きさ", 1.),
            ("motion.speed", "動きの速さ", 1.),
        ] {
            if k == Layer && name == "motion.z" {
                continue;
            }
            let f = field(k, name, label, Type::Number).default_value(Value::Number(v));
            add(m, [if v == 1. { f.range(0.01, 100.) } else { f }]);
        }
    }
    for k in [Layer, Object, Paint, Cell, Note, Measurement] {
        add(
            m,
            [
                field(k, "start", "開始", Type::Time),
                field(k, "end", "終了", Type::Time),
            ],
        )
    }
    add(
        m,
        [
            field(Correction, "target", "補正先", Type::Address),
            field(Correction, "delta", "補正量", Type::Dynamic).animated(),
            flag(Correction, "enabled", "有効", true),
            field(Correction, "element", "生成した部品", Type::Element),
            field(Key, "time", "時刻", Type::Time),
            field(Key, "value", "値", Type::Dynamic),
        ],
    )
}
