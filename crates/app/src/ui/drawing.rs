use super::*;
pub(super) fn register(r: &mut Registry) {
    for (id, name, key, aliases, activate) in [
        (
            "brush",
            "ブラシ",
            Key::B,
            "筆 brush",
            (|d: &mut Doc| d.tool(Key::B)) as registry::Run,
        ),
        ("eraser", "消しゴム", Key::E, "eraser", |d| {
            d.tool(Key::E)
        }),
        ("hand", "表示を移動", Key::H, "手のひら pan", |d| {
            d.tool(Key::H)
        }),
    ] {
        r.tool(registry::Tool {
            id,
            name,
            key,
            aliases,
            activate,
        })
    }
}
