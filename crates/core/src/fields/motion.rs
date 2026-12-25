use super::*;
pub(super) fn fields(m: &mut Fields) {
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
