use super::*;
use std::collections::BTreeSet;
use theo_core::{
    Id as Obj, Kind as K, Op, Value as V,
    storage::clips::calculations::{Control, Group, Library},
};

use std::sync::atomic::{AtomicU64, Ordering};
static CHANGES: AtomicU64 = AtomicU64::new(0);
pub(super) fn invalidate() {
    CHANGES.fetch_add(1, Ordering::Relaxed);
}
struct Entry {
    key: String,
    group: Group,
    texture: Option<(usize, TextureHandle)>,
}
#[derive(Default)]
pub(super) struct State {
    entries: Vec<Entry>,
    loaded: bool,
    generation: u64,
    edit: Option<(String, String, bool)>,
    deleted: Vec<(u64, Group)>,
    drag: Option<String>,
    hover: Option<(String, Vec<Obj>, bool)>,
    active: Option<(String, Vec<Obj>, u64, f64)>,
    pub(super) trial: Option<Project>,
    pub(super) invalid: Option<Obj>,
}
impl State {
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
    fn load(&mut self) -> Result<(), String> {
        let lib = Library::open()?;
        let mut entries = vec![];
        let mut error = None;
        for key in lib.keys()? {
            match key.and_then(|key| Ok((lib.read(&key)?, key))) {
                Ok((group, key)) => entries.push(Entry {
                    group,
                    key,
                    texture: None,
                }),
                Err(e) => error = Some(e),
            }
        }
        entries.sort_by(|a, b| a.group.name.cmp(&b.group.name).then(a.key.cmp(&b.key)));
        self.entries = entries;
        self.loaded = true;
        self.generation = CHANGES.load(Ordering::Relaxed);
        error.map_or(Ok(()), Err)
    }
}

pub(super) fn source(d: &Doc, ids: &[Obj]) -> Option<Obj> {
    d.editor
        .project()
        .items(K::Wire)
        .filter(|w| w.address("to").is_ok_and(|a| ids.contains(&a.0)))
        .filter_map(|w| w.address("from").ok())
        .map(|a| a.0)
        .find(|id| id.0 == K::Node)
}
pub(super) fn menu(d: &mut Doc, ui: &mut Ui, id: Obj) {
    if id.0 == K::Node && ui.button("棚に入れる").clicked() {
        save(d, id);
        ui.close();
    }
}
pub(super) fn save(d: &mut Doc, id: Obj) {
    let result = Group::capture_motion(d.editor.project(), id)
        .and_then(|g| Ok((Library::open()?.save(&g)?, g.name)));
    match result {
        Ok((key, name)) => {
            let s = &mut d.state.calculations;
            s.loaded = false;
            s.edit = Some((key, name, true));
            d.show_pane(references::tab());
        }
        Err(e) => d.error = e,
    }
}
pub(super) fn can_restore(d: &Doc) -> bool {
    d.state
        .calculations
        .deleted
        .last()
        .is_some_and(|(rev, _)| *rev == d.editor.project().revision)
}
pub(super) fn restore(d: &mut Doc) -> bool {
    if !can_restore(d) {
        return false;
    }
    let s = &mut d.state.calculations;
    if let Some((_, g)) = s.deleted.last() {
        match Library::open().and_then(|lib| lib.save(g)) {
            Ok(_) => {
                s.deleted.pop();
                s.loaded = false;
            }
            Err(e) => d.error = e,
        }
    }
    true
}
pub(super) fn rows(d: &mut Doc, ui: &mut Ui, accept: impl Fn(&str) -> bool) {
    let targets = if d.screen_id() == "scene" {
        scene::selected(d)
    } else {
        d.selection()
    };
    let s = &mut d.state.calculations;
    if (!s.loaded || s.generation != CHANGES.load(Ordering::Relaxed))
        && let Err(e) = s.load()
    {
        d.error = e;
    }
    let frame = ui.input(|i| (i.time * 12.) as usize);
    for entry in &mut s.entries {
        let key = &entry.key;
        let group = &mut entry.group;
        if let Some((k, name, focus)) = &mut s.edit
            && k == key
        {
            let r = ui
                .add(
                    TextEdit::singleline(name)
                        .char_limit(80)
                        .desired_width(ui.available_width()),
                )
                .accessible_name("動きの名前");
            if std::mem::take(focus) {
                r.request_focus();
                r.scroll_to_me(None);
            }
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                s.edit = None;
            } else if r.lost_focus() || r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                let mut next = group.clone();
                next.name = name.trim().into();
                match Library::open().and_then(|lib| lib.replace(key, &next)) {
                    Ok(()) => {
                        *group = next;
                        s.edit = None;
                    }
                    Err(e) => {
                        d.error = e;
                        *focus = true;
                    }
                }
            }
            continue;
        }
        if !accept(&group.name) {
            continue;
        }
        ui.push_id(key, |ui| {
            let r = if group.function().is_some() {
                ui.add(
                    Button::new(group.name.as_str())
                        .truncate()
                        .sense(Sense::click_and_drag()),
                )
            } else {
                if entry.texture.as_ref().is_none_or(|(n, _)| *n != frame) {
                    let pixels = group.thumbnail_at(frame);
                    let image = ColorImage::from_rgba_unmultiplied([96, 48], pixels.as_flattened());
                    if let Some((n, t)) = &mut entry.texture {
                        *n = frame;
                        t.set(image, TextureOptions::LINEAR);
                    } else {
                        entry.texture = Some((
                            frame,
                            ui.ctx().load_texture(key, image, TextureOptions::LINEAR),
                        ));
                    }
                }
                let tex = &entry.texture.as_ref().unwrap().1;
                let image = Image::new((tex.id(), vec2(64., 32.)));
                let r = ui.add(
                    Button::new((image, group.name.as_str()))
                        .frame(false)
                        .truncate()
                        .sense(Sense::click_and_drag()),
                );
                if r.visible() {
                    ui.ctx().request_repaint_after(Duration::from_millis(83));
                }
                r
            };
            if r.drag_started() {
                s.drag = Some(key.clone());
            }
            if (r.hovered() || r.clicked())
                && !targets.is_empty()
                && s.drag.is_none()
                && !r.context_menu_opened()
            {
                s.hover = Some((key.clone(), targets.clone(), r.clicked()));
            }
            r.context_menu(|ui| {
                if ui.button("名前を変える").clicked() {
                    s.edit = Some((key.clone(), group.name.clone(), true));
                    ui.close();
                }
                if ui.button("削除").clicked() {
                    match Library::open().and_then(|lib| lib.remove(key)) {
                        Ok(g) => {
                            s.deleted.push((d.editor.project().revision, g));
                            s.loaded = false;
                            s.hover = None;
                        }
                        Err(e) => d.error = e,
                    }
                    ui.close();
                }
            });
        });
    }
}
pub(super) fn drop_on(d: &mut Doc, ui: &Ui, r: &Response, id: Obj) {
    let s = &mut d.state.calculations;
    if r.contains_pointer()
        && let Some(key) = &s.drag
    {
        s.hover = Some((
            key.clone(),
            vec![id],
            ui.input(|i| i.pointer.primary_released()),
        ));
    }
    if s.invalid == Some(id) {
        let pos = if s.drag.is_some() {
            ui.input(|i| i.pointer.interact_pos())
                .unwrap_or(r.rect.center())
        } else {
            r.rect.right_center() - vec2(12., 0.)
        };
        ui.painter().text(
            pos,
            Align2::CENTER_CENTER,
            "×",
            FontId::proportional(20.),
            RED,
        );
    }
}
pub(super) fn finish(d: &mut Doc, ui: &Ui) {
    let s = &mut d.state.calculations;
    if ui.input(|i| !i.focused || i.key_pressed(Key::Escape)) {
        s.hover = None;
        s.drag = None;
    }
    if !ui.input(|i| i.pointer.primary_down()) {
        s.drag = None;
    }
    let Some((key, targets, commit)) = s.hover.take() else {
        s.invalid = None;
        if s.trial.take().is_some() {
            d.refresh = true;
            ui.ctx().request_repaint();
        }
        s.active = None;
        return;
    };
    let Some(entry) = s.entries.iter().find(|e| e.key == key) else {
        return;
    };
    let rev = d.editor.project().revision;
    let now = ui.input(|i| i.time);
    if s.active
        .as_ref()
        .is_none_or(|(k, t, r, _)| k != &key || t != &targets || *r != rev)
    {
        let mut trial = Editor::new(d.editor.project().clone());
        let valid = entry.group.place(&mut trial, &targets, &[]).is_ok();
        s.trial = (valid && s.drag.is_none()).then(|| trial.project().clone());
        d.refresh = true;
        s.invalid = if !valid {
            targets.first().copied()
        } else {
            None
        };
        s.active = Some((key, targets.clone(), rev, now));
        ui.ctx().request_repaint();
    }
    if s.drag.is_some() && s.trial.take().is_some() {
        d.refresh = true;
    }
    if s.invalid.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::NotAllowed);
        return;
    }
    if commit {
        s.active = None;
        s.trial = None;
        match place_checked(&entry.group, &mut d.editor, &targets) {
            Ok(_) => {
                d.select(targets);
                d.changed();
            }
            Err(e) => d.error = e,
        }
    } else if let (Some(p), Some((_, _, _, start))) = (&mut s.trial, &s.active) {
        p.workspace.time = d.editor.project().workspace.time + now - start;
        d.refresh = true;
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}
pub(super) fn settings(d: &mut Doc, ui: &mut Ui) {
    let p = if d.state.calculations.trial.is_some() {
        d.editor.project()
    } else {
        d.displayed()
    };
    let mut ids: BTreeSet<_> = d.selection().into_iter().collect();
    loop {
        let before = ids.len();
        for w in p.items(K::Wire) {
            if let (Ok(a), Ok(b)) = (w.address("from"), w.address("to"))
                && ids.contains(&b.0)
                && a.0.0 == K::Node
            {
                ids.insert(a.0);
            }
        }
        if before == ids.len() {
            break;
        }
    }
    let mut ops = vec![];
    let mut dragging = false;
    for id in ids.into_iter().filter(|id| id.0 == K::Node) {
        let Ok(V::Text(text)) = p.read_value(&id.at("shelfControls")) else {
            continue;
        };
        let Ok(controls) = serde_json::from_str::<Vec<Control>>(&text) else {
            continue;
        };
        for c in controls {
            let a = id.at(&c.input.1);
            let Ok(V::Number(mut value)) = p.read_value(&a) else {
                continue;
            };
            if !p.keys(&a).is_empty() || p.items(K::Wire).any(|w| w.address("to") == Ok(&a)) {
                continue;
            }
            let speed = a.1 == "period" && c.name == "速さ";
            if speed {
                value = value.recip();
            }
            ui.horizontal(|ui| {
                let label = ui.label(&c.name);
                let range = if speed {
                    0.000001..=1000.
                } else {
                    c.min..=c.max
                };
                let r = ui
                    .add(
                        DragValue::new(&mut value)
                            .range(range)
                            .speed(0.01)
                            .update_while_editing(false),
                    )
                    .labelled_by(label.id);
                if r.changed() {
                    dragging = r.dragged();
                    ops.push(Op::Set(
                        a,
                        V::Number(if speed { value.recip() } else { value }),
                    ));
                }
            });
        }
    }
    if dragging {
        d.preview_ops(ops);
    } else if !ops.is_empty() {
        d.apply_ops(ops);
    }
}

pub(super) fn check_paint(source: &str) -> Result<(), String> {
    render::hand::check(source)
        .map_err(|_| "式を描けません。式を開いて試し描きを確認してください。".into())
}

fn place_checked(group: &Group, editor: &mut Editor, owners: &[Obj]) -> Result<(), String> {
    if let Some((source, _)) = group.function() {
        check_paint(source)?;
    }
    group.place(editor, owners, &[]).map(drop)
}

pub(super) fn paint_menu(d: &mut Doc, ui: &mut Ui, owners: &[Obj]) {
    let p = d.editor.project();
    let fixed = p.fixed();
    if owners.is_empty()
        || !owners.iter().all(|&id| {
            !fixed.contains(&id)
                && match id.0 {
                    K::Layer | K::Object => p.stage_of(id) == Ok(Some(p.selected_stage())),
                    K::Stage => id == p.selected_stage(),
                    _ => false,
                }
        })
    {
        return;
    }
    ui.menu_button("棚の効果を使う", |ui| {
        let state = &mut d.state.calculations;
        if (!state.loaded || state.generation != CHANGES.load(Ordering::Relaxed))
            && let Err(e) = state.load()
        {
            d.error = e;
        }
        let mut choice = None;
        for entry in &state.entries {
            if entry.group.function().is_some() && ui.button(&entry.group.name).clicked() {
                choice = Some(entry.group.clone());
                ui.close();
            }
        }
        if let Some(group) = choice {
            match place_checked(&group, &mut d.editor, owners) {
                Ok(_) => d.changed(),
                Err(e) => d.error = e,
            }
        }
    });
}

#[test]
fn broken_shelf_function_keeps_the_last_picture() {
    let mut editor = Editor::new(Project::new("線".into(), 64, 48).unwrap());
    let before = render::png(editor.project(), 0.).unwrap();
    let group = Group::paint("光".into(), "#".into(), 0.).unwrap();
    assert!(place_checked(&group, &mut editor, &[theo_core::FIRST]).is_err());
    assert_eq!(render::png(editor.project(), 0.).unwrap(), before);
}
