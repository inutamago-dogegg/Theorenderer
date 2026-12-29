use super::*;

pub(super) fn steps(steps: &mut Vec<Step>) {
    new_work(steps);
    steps.extend([
        // 層一覧を描く間にサムネイルを受け取る。資料に移ると更新されない。
        Check("全層のサムネイル", |d| {
            d.thumbs.images.len() == d.editor.project().layers().len()
        }),
        Press(Key::Num2),
        Check("資料", |d| d.screen_id() == "references"),
        PasteReference,
        Check("貼り付け", |d| d.state.references.picture_ready()),
        Check("貼り付け直後は記録なし", |d| {
            d.editor.project().items(theo_core::Kind::Note).count() == 0
        }),
        Click("全体を残す"),
        Check("最初の記録", |d| {
            d.editor.project().items(theo_core::Kind::Note).count() == 1
        }),
        Click("全体を残す"),
        Check("二つ目の記録", |d| {
            d.editor.project().items(theo_core::Kind::Note).count() == 2
        }),
        Tap("絵を測る"),
        Check("配色と明るさ", |d| d.state.references.measured()),
        Shot("measure"),
        Tap("測った値を残す"),
        Check("測った値", |d| {
            ready(d)
                && d.editor
                    .project()
                    .items(theo_core::Kind::Measurement)
                    .count()
                    == 1
        }),
        Click("似た資料"),
        Shot("start"),
        Click("記録を開く"),
        Check("記録の絵", |d| {
            ready(d) && d.state.references.opened_example()
        }),
        Press(Key::Escape),
        Check("制作", |d| d.screen_id() == "canvas"),
        Close,
    ]);
}
