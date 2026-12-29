use super::*;
use theo_core::{Id as StageId, Kind};

pub(super) struct Form {
    stage: StageId,
    name: String,
    size: (u32, u32),
    seconds: f64,
}
impl Form {
    fn current(p: &Project) -> Self {
        let stage = p.selected_stage();
        Self {
            stage,
            name: p.stage_name(stage),
            size: p.size(),
            seconds: p.stage_duration(stage),
        }
    }
}

#[derive(Clone, Copy)]
enum Action {
    Switch(StageId),
    Add(bool),
    Save,
    Move(bool),
    Delete,
    Place(StageId, bool),
}

impl Doc {
    pub(super) fn open_stages(&mut self) {
        self.stage_form = Some(Form::current(self.editor.project()));
    }
    pub(super) fn stage_menu(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        if p.items(Kind::Stage).nth(1).is_none() {
            return;
        }
        let current = p.selected_stage();
        let label = p.stage_name(current);
        let mut action = None;
        ui.menu_button(label.chars().take(10).collect::<String>(), |ui| {
            ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                for id in p.stage_ids() {
                    if ui
                        .selectable_label(id == current, p.stage_name(id))
                        .clicked()
                        && id != current
                    {
                        action = Some(Action::Switch(id));
                        ui.close();
                    }
                }
            });
            if ui.button("舞台の管理").clicked() {
                ui.close();
                action = Some(Action::Switch(current));
            }
        })
        .response
        .accessible_name("舞台を切り替える")
        .on_hover_text(label);
        if let Some(Action::Switch(id)) = action {
            if id == current {
                self.open_stages()
            } else {
                self.stage_action(Action::Switch(id));
            }
        }
    }
    pub(super) fn stage_window(&mut self, ctx: &Context) {
        let Some(mut form) = self.stage_form.take() else {
            return;
        };
        let p = self.editor.project();
        if form.stage != p.selected_stage() {
            form = Form::current(p);
        }
        let ids = p.stage_ids();
        let mut open = true;
        let mut action = None;
        Window::new("舞台の管理")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(366.)
            .default_pos(ctx.content_rect().center_top() + vec2(-183., 96.))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("舞台を追加").clicked() {
                        action = Some(Action::Add(false));
                    }
                    if ui.button("舞台を複製").clicked() {
                        action = Some(Action::Add(true));
                    }
                    if ui
                        .add_enabled(ids.len() > 1, Button::new("舞台を削除"))
                        .clicked()
                    {
                        action = Some(Action::Delete);
                    }
                });
                ui.separator();
                ScrollArea::vertical().max_height(166.).show(ui, |ui| {
                    for &id in &ids {
                        ui.push_id(id, |ui| {
                            ui.horizontal(|ui| {
                                let name = p.stage_name(id);
                                if ui
                                    .add_sized(
                                        [164., 24.],
                                        Button::selectable(id == form.stage, name.as_str())
                                            .truncate(),
                                    )
                                    .on_hover_text(name.as_str())
                                    .clicked()
                                    && id != form.stage
                                {
                                    action = Some(Action::Switch(id));
                                }
                                if id == form.stage {
                                    if ui
                                        .add_enabled(ids.first() != Some(&id), Button::new("上へ"))
                                        .clicked()
                                    {
                                        action = Some(Action::Move(true));
                                    }
                                    if ui
                                        .add_enabled(ids.last() != Some(&id), Button::new("下へ"))
                                        .clicked()
                                    {
                                        action = Some(Action::Move(false));
                                    }
                                } else if p.can_place_stage(form.stage, id) {
                                    ui.menu_button("レイヤーとして置く", |ui| {
                                        ui.label("終わった後");
                                        for (hold, label) in
                                            [(true, "最後の絵で止める"), (false, "消す")]
                                        {
                                            if ui.button(label).clicked() {
                                                action = Some(Action::Place(id, hold));
                                                ui.close();
                                            }
                                        }
                                    })
                                    .response
                                    .accessible_name(format!("{name}をレイヤーとして置く"));
                                }
                            });
                        });
                    }
                });
                ui.separator();
                widgets::setting(ui, "名前", |ui, _| {
                    ui.add(TextEdit::singleline(&mut form.name).desired_width(214.))
                        .accessible_name("舞台の名前");
                });
                widgets::setting(ui, "大きさ", |ui, _| {
                    ui.add(widgets::number(
                        "舞台の幅",
                        DragValue::new(&mut form.size.0)
                            .range(1..=8192)
                            .suffix(" px"),
                    ));
                    ui.label("×");
                    ui.add(widgets::number(
                        "舞台の高さ",
                        DragValue::new(&mut form.size.1)
                            .range(1..=8192)
                            .suffix(" px"),
                    ));
                });
                widgets::setting(ui, "長さ", |ui, _| {
                    ui.add(widgets::number(
                        "舞台の長さ",
                        DragValue::new(&mut form.seconds)
                            .speed(0.1)
                            .range(0.01..=86400.)
                            .suffix(" 秒"),
                    ));
                });
                let now = Form::current(p);
                let changed =
                    (&form.name, form.size, form.seconds) != (&now.name, now.size, now.seconds);
                if ui
                    .add_enabled(changed, widgets::primary_button("舞台に反映"))
                    .clicked()
                {
                    action = Some(Action::Save);
                }
            });
        if open {
            self.stage_form = Some(form);
        }
        if let Some(a) = action {
            self.stage_action(a);
        }
    }
    fn stage_action(&mut self, action: Action) {
        self.finish_field_change();
        self.finish_letters();
        self.finish_input();
        self.cancel_preview();
        let selected = self.state.selection.clone();
        let before = self.editor.project().selected_stage();
        let result = match action {
            Action::Switch(id) => self.editor.switch_stage(id, selected).map(|_| ()),
            Action::Add(copy) => self.editor.add_stage(copy, selected).map(|_| ()),
            Action::Move(up) => self.editor.move_stage(up),
            Action::Delete => self.editor.delete_stage(),
            Action::Save => {
                let Some(f) = &self.stage_form else { return };
                self.editor.configure_stage(&f.name, f.size, f.seconds)
            }
            Action::Place(id, hold) => self.editor.place_stage(id, hold),
        };
        if let Err(e) = result {
            self.error = e.into();
            return;
        }
        if before != self.editor.project().selected_stage() {
            self.stage_changed(before);
        } else if matches!(action, Action::Place(..)) {
            self.state.selection.clear();
            self.reveal = true;
        }
        if self.stage_form.is_some() {
            self.open_stages();
        }
        if matches!(action, Action::Save) {
            self.export.stage_changed();
        }
        if matches!(action, Action::Save | Action::Place(..)) {
            self.stage_form = None;
        }
        self.changed();
    }
    pub(super) fn stage_changed(&mut self, before: StageId) {
        self.state.playing = false;
        self.state.compare.leave_stage();
        self.state.groups.clear();
        self.face_target(None);
        self.state.selection = self.editor.project().stage_selection();
        self.editor.selection = None;
        self.fit = false;
        self.reveal = true;
        let open = self.state.motion.open;
        let next = self
            .stage_motion
            .remove(&self.editor.project().selected_stage())
            .unwrap_or_default();
        self.stage_motion
            .insert(before, std::mem::replace(&mut self.state.motion, next));
        self.state.motion.open = open;
        self.export.stage_changed();
    }
    pub(super) fn stage_end(&mut self, ui: &mut Ui) {
        let l = &self.editor.project().layers()[self.selected_index()];
        if !registry::applies(self.editor.project(), l.uid(), "holdLast") {
            return;
        }
        let hold = l.hold_last();
        let mut next = hold;
        widgets::setting(ui, "終わった後", |ui, _| {
            ui.selectable_value(&mut next, true, "最後の絵で止める");
            ui.selectable_value(&mut next, false, "消す");
        });
        if next != hold {
            match self.editor.set_stage_hold(next) {
                Ok(()) => self.changed(),
                Err(e) => self.error = e.into(),
            }
        }
    }
}
