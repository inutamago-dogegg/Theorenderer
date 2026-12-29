use super::*;

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    steps.extend([
        Shot("start"),
        Click("nodes"),
        Click("街灯"),
        Check("追加した街灯を選択", |d| {
            let selected = d.selection();
            d.editor.project().items(theo_core::Kind::Object).any(|i| {
                selected == [i.id]
                    && matches!(i.values.get("name"), Some(theo_core::Value::Text(name)) if name == "街灯")
            })
        }),
        Click("列全体を上下に揺らす"),
        Click("ばねで揺らす"),
        Click("動きを固定"),
        Check("揺れを固定", |d| {
            d.editor
                .project()
                .items(theo_core::Kind::Node)
                .any(|i| theo_core::eval::dynamics::saved(i, "bake").len() == 181)
        }),
        Click("90コマ目へ"),
        Check("途中に戻る", |d| {
            d.editor.project().workspace.time == 1.5
        }),
        Shot("spring"),
        Click("今のコマから固定解除"),
        Check("前半を残す", |d| {
            d.editor
                .project()
                .items(theo_core::Kind::Node)
                .any(|i| theo_core::eval::dynamics::saved(i, "bake").len() == 90)
        }),
        Click("向きを反転"),
        Click("動きを固定"),
        Check("直した揺れ", |d| {
            d.editor.project().items(theo_core::Kind::Node).any(|i| {
                let a = theo_core::eval::dynamics::saved(i, "bake");
                let b = theo_core::eval::dynamics::saved(i, "previousBake");
                a.len() == 181 && b.len() == 181 && a[..90] == b[..90] && a[90] != b[90]
            })
        }),
        Shot("revised"),
        Close,
    ]);
}
