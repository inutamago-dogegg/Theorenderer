use super::*;
use theo_core::Id as StageId;

pub(super) struct Form {
    stage: StageId,
    name: String,
    size: (u32, u32),
    seconds: f64,
    rename: bool,
    focus: bool,
    drag: Option<StageId>,
}

impl Form {
    fn current(p: &Project) -> Self {
        let stage = p.selected_stage();
        Self {
            stage,
            name: p.stage_name(stage),
            size: p.size(),
            seconds: p.stage_duration(stage),
            rename: false,
            focus: false,
            drag: None,
        }
    }

    fn numbers(&mut self, ui: &mut Ui) -> (bool, bool) {
        let mut changed = false;
        let mut dragging = false;
        let mut number = |ui: &mut Ui, label: &str, value: DragValue<'_>| {
            let r = ui
                .add(widgets::number(
                    label,
                    value
                        .clamp_existing_to_range(false)
                        .update_while_editing(false),
                ))
                .on_hover_text(label);
            changed |= r.changed() || r.drag_stopped();
            dragging |= r.dragged();
        };
        number(
            ui,
            "キャンバスの幅",
            DragValue::new(&mut self.size.0).range(1..=8192),
        );
        ui.label("×");
        number(
            ui,
            "キャンバスの高さ",
            DragValue::new(&mut self.size.1)
                .range(1..=8192)
                .suffix(" px"),
        );
        number(
            ui,
            "キャンバスの長さ",
            DragValue::new(&mut self.seconds)
                .speed(0.1)
                .range(0.01..=86400.)
                .max_decimals(2)
                .suffix(" 秒"),
        );
        (changed, dragging)
    }
}

#[derive(Clone, Copy)]
enum Action {
    Switch(StageId),
    Add(Option<StageId>),
    Save,
    Move(StageId, StageId),
    Delete(StageId),
    Place(StageId, bool),
    Join,
}

pub(in crate::ui) const JOIN: &str = "順につなぐ";

/// つなぐ物が二つ以上あるか、つないだ映像に足す物がある。
fn can_join(p: &Project) -> bool {
    p.unjoined().len() + usize::from(p.joined().is_some()) > 1
}

fn menu(ui: &mut Ui, p: &Project, id: StageId, action: &mut Option<Action>) {
    if ui.button("複製").clicked() {
        *action = Some(Action::Add(Some(id)));
        ui.close();
    }
    if ui.button("削除").clicked() {
        *action = Some(Action::Delete(id));
        ui.close();
    }
    if can_join(p) && ui.button(JOIN).clicked() {
        *action = Some(Action::Join);
        ui.close();
    }
    if id != p.selected_stage() && p.can_place_stage(p.selected_stage(), id) {
        ui.menu_button("レイヤーとして置く", |ui| {
            ui.label("終わった後");
            for (hold, label) in [(true, "最後の絵で止める"), (false, "消す")] {
                if ui.button(label).clicked() {
                    *action = Some(Action::Place(id, hold));
                    ui.close();
                }
            }
        });
    }
}

impl Doc {
    pub(super) fn stage_menu(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let ids = p.stage_ids();
        let current = p.selected_stage();
        let mut f = self
            .stage_form
            .take()
            .filter(|f| f.stage == current)
            .unwrap_or_else(|| Form::current(p));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        let mut action = None;
        let mut save = false;
        let mut dragging = false;
        let mut rename = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.spacing_mut().button_padding.x = 3.;
            ui.spacing_mut().interact_size.x = 30.;
            let narrow = ids.len() > 1 && ui.available_width() < 440.;
            let room = (ui.available_width() - if narrow { 34. } else { 225. }).max(0.);
            if ids.len() > 1 {
                let overflow = room < ids.len() as f32 * 86.;
                let space = if overflow {
                    (room - 28.).max(44.)
                } else {
                    room
                };
                let count = ((space / 86.) as usize).clamp(1, ids.len());
                let width = (space / count as f32 - 3.).min(138.);
                let index = ids.iter().position(|id| *id == current).unwrap_or_default();
                // クリックしたタブは、続けて同じ場所で名前を変えられるよう動かさない。
                let start = self.stage_start.clamp(
                    (index + 1).saturating_sub(count),
                    index.min(ids.len() - count),
                );
                self.stage_start = start;
                let mut target = None;
                for &id in &ids[start..start + count] {
                    ui.push_id(id, |ui| {
                        let active = id == current;
                        if active && f.rename {
                            let r = ui
                                .add_sized(
                                    [width, 23.],
                                    TextEdit::singleline(&mut f.name).desired_width(width),
                                )
                                .accessible_name("キャンバスの名前");
                            if f.focus {
                                r.request_focus();
                                f.focus = false;
                            } else if r.lost_focus() || escape {
                                f.rename = false;
                                save = !escape && f.name.trim() != p.stage_name(current);
                            }
                            return;
                        }
                        let name = p.stage_name(id);
                        let button = Button::selectable(active, &name)
                            .truncate()
                            .sense(Sense::click_and_drag());
                        let r = ui.add_sized([width, 23.], button).on_hover_text(&name);
                        if r.double_clicked() {
                            rename = true;
                        }
                        if r.clicked() && !active {
                            action = Some(Action::Switch(id));
                        }
                        if r.drag_started_by(PointerButton::Primary) {
                            f.drag = Some(id);
                        }
                        if r.contains_pointer() {
                            target = Some(id);
                            if let Some(from) = f.drag
                                && from != id
                            {
                                ui.painter().rect_stroke(
                                    r.rect,
                                    2,
                                    Stroke::new(1., RED),
                                    StrokeKind::Inside,
                                );
                            }
                        }
                        r.context_menu(|ui| menu(ui, p, id, &mut action));
                    });
                }
                if escape {
                    f.drag = None;
                }
                if ui.input(|i| i.pointer.primary_released())
                    && let (Some(from), Some(to)) = (f.drag.take(), target)
                    && from != to
                {
                    action = Some(Action::Move(from, to));
                }
                if overflow {
                    ui.menu_button("…", |ui| {
                        ScrollArea::vertical().max_height(240.).show(ui, |ui| {
                            for &id in &ids {
                                let name = p.stage_name(id);
                                let r = ui
                                    .add_sized(
                                        [180., 23.],
                                        Button::selectable(id == current, name.as_str()).truncate(),
                                    )
                                    .on_hover_text(&name);
                                if r.clicked() {
                                    if id != current {
                                        action = Some(Action::Switch(id));
                                    }
                                    ui.close();
                                }
                                r.context_menu(|ui| menu(ui, p, id, &mut action));
                            }
                        });
                    })
                    .response
                    .accessible_name("キャンバス一覧")
                    .on_hover_text("キャンバス一覧");
                }
            }
            if ui
                .button("＋")
                .accessible_name("キャンバスを追加")
                .on_hover_text("キャンバスを追加")
                .clicked()
            {
                action = Some(Action::Add(None));
            }
            if can_join(p) && ui.available_width() > 300. {
                let join = ui
                    .button(JOIN)
                    .on_hover_text("キャンバスを順につないで一本の映像にする");
                #[cfg(feature = "replay")]
                crate::ui::replay::mark(JOIN, &join);
                if join.clicked() {
                    action = Some(Action::Join);
                }
            }
            ui.allocate_ui_with_layout(
                vec2(190., 23.),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let (changed, held) = ui
                        .push_id(("canvas-size", current), |ui| f.numbers(ui))
                        .inner;
                    dragging = held;
                    save |= changed
                        && !held
                        && (f.size != p.size() || f.seconds != p.stage_duration(current));
                },
            );
        });
        if escape && dragging {
            ui.ctx().stop_dragging();
        }
        if save && !escape {
            self.stage_form = Some(f);
            self.stage_action(Action::Save);
            self.stage_form = None;
        } else if !escape && (f.rename || dragging || f.drag.is_some()) {
            self.stage_form = Some(f);
        }
        if let Some(a) = action {
            self.stage_action(a);
        }
        if rename {
            let mut f = Form::current(self.editor.project());
            f.rename = true;
            f.focus = true;
            self.stage_form = Some(f);
        }
    }
    pub(in crate::ui) fn open_stage(&mut self, id: StageId) {
        self.stage_action(Action::Switch(id));
    }
    pub(in crate::ui) fn can_join(&self) -> bool {
        can_join(self.editor.project())
    }
    pub(in crate::ui) fn join(&mut self) {
        self.stage_action(Action::Join);
    }
    fn stage_action(&mut self, action: Action) {
        self.finish_field_change();
        self.finish_letters();
        self.finish_input();
        self.cancel_preview();
        if let Action::Add(Some(id)) | Action::Delete(id) = action
            && id != self.editor.project().selected_stage()
        {
            let old = self.editor.project().selected_stage();
            if let Err(e) = self.editor.switch_stage(id, self.state.selection.clone()) {
                self.error = e.into();
                return;
            }
            self.stage_changed(old);
        }
        let selected = self.state.selection.clone();
        let before = self.editor.project().selected_stage();
        let result = match action {
            Action::Switch(id) => self.editor.switch_stage(id, selected).map(|_| ()),
            Action::Add(copy) => self.editor.add_stage(copy.is_some(), selected).map(|_| ()),
            Action::Move(from, to) => self.editor.move_stage_to(from, to),
            Action::Delete(_) => self.editor.delete_stage(),
            Action::Save => {
                let Some(f) = &self.stage_form else { return };
                self.editor.configure_stage(&f.name, f.size, f.seconds)
            }
            Action::Place(id, hold) => self.editor.place_stage(id, hold),
            Action::Join => self.editor.join_stages(selected).map(|_| ()),
        };
        if let Err(e) = result {
            self.error = e.into();
            return;
        }
        if before != self.editor.project().selected_stage() {
            self.stage_changed(before);
            // 足したキャンバスは、新しい作品と同じように全体を見せる。
            self.fit = matches!(action, Action::Add(None) | Action::Join);
            if matches!(action, Action::Join) {
                self.state.motion.open = true;
            }
        } else if matches!(action, Action::Place(..)) {
            self.state.selection.clear();
            self.reveal = true;
        }
        if matches!(action, Action::Save) {
            self.export.stage_changed();
        }
        self.changed();
    }
    pub(super) fn stage_changed(&mut self, before: StageId) {
        self.stage_form = None;
        self.fitting.cancel();
        self.state.playing = false;
        self.state.compare.leave_stage();
        self.state.groups.clear();
        self.face_target(None);
        self.state.selection = self.editor.project().stage_selection();
        self.editor.clear_stage_selection();
        self.refresh_area();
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
