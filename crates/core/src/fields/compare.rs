use super::*;
pub(super) fn fields(m: &mut Fields) {
    add(
        m,
        [
            flag(Variant, "pinned", "残す", false),
            field(Variant, "preview", "比較する時刻", Type::Time),
            text(Variant, "reason", "採用理由"),
            link(Variant, "note", "記録", Note),
        ],
    )
}
