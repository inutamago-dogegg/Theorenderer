use super::*;

#[derive(Clone, Copy)]
pub(in crate::ui) enum Icon {
    Add,
    Copy(bool),
    Remove,
    Eye(bool),
    Lock(bool),
    Undo,
    Redo,
}
pub(in crate::ui) fn icon(ui: &mut Ui, kind: Icon, label: &str, enabled: bool) -> Response {
    let (r, res) = ui.allocate_exact_size(
        vec2(27., 26.),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    res.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let painter = ui.painter();
    let c = r.center();
    if enabled && res.hovered() {
        painter.rect_filled(r, 3, PAPER);
    }
    let color = if enabled {
        DARK
    } else {
        Color32::from_gray(157)
    };
    let pen = Stroke::new(1.6, color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(
            points.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            pen,
        ));
    };
    match kind {
        Icon::Copy(true) => {
            for x in [-5., 5.] {
                painter.rect_stroke(
                    Rect::from_center_size(c + vec2(x, 0.), vec2(11., 10.)),
                    5,
                    pen,
                    StrokeKind::Inside,
                );
            }
            line(&[(-5., 0.), (5., 0.)]);
        }
        Icon::Copy(false) => {
            line(&[(-3., 4.), (-8., 4.), (-8., -9.), (3., -9.), (3., -4.)]);
            painter.rect_stroke(
                Rect::from_min_max(c + vec2(-4., -5.), c + vec2(9., 9.)),
                2,
                pen,
                StrokeKind::Inside,
            );
        }
        Icon::Add => {
            painter.rect_stroke(r.shrink(5.), 2, pen, StrokeKind::Inside);
            line(&[(-4., 0.), (4., 0.)]);
            line(&[(0., -4.), (0., 4.)]);
        }
        Icon::Remove => {
            line(&[(-6., -4.), (-5., 7.), (5., 7.), (6., -4.)]);
            line(&[(-8., -5.), (8., -5.)]);
            line(&[(-3., -7.), (3., -7.)]);
            for x in [-2., 2.] {
                line(&[(x, -2.), (x, 4.)]);
            }
        }
        Icon::Lock(locked) => {
            painter.rect_stroke(
                Rect::from_center_size(c + vec2(0., 3.), vec2(13., 10.)),
                2,
                pen,
                StrokeKind::Inside,
            );
            let x = if locked { 4. } else { 9. };
            line(&[
                (-4., -2.),
                (-4., -6.),
                (-2., -9.),
                (x - 2., -9.),
                (x, -6.),
                (x, if locked { -2. } else { -5. }),
            ]);
            line(&[(0., 2.), (0., 5.)]);
        }
        Icon::Eye(visible) => {
            line(&[
                (-9., 0.),
                (-5., -4.),
                (0., -5.),
                (5., -4.),
                (9., 0.),
                (5., 4.),
                (0., 5.),
                (-5., 4.),
                (-9., 0.),
            ]);
            if visible {
                painter.circle_filled(c, 2.8, color);
            } else {
                line(&[(-8., 7.), (8., -7.)]);
            }
        }
        Icon::Undo | Icon::Redo => {
            let k = if matches!(kind, Icon::Undo) { 1. } else { -1. };
            line(&[
                (-8. * k, -2.),
                (1. * k, -2.),
                (5. * k, 0.),
                (7. * k, 3.),
                (7. * k, 7.),
            ]);
            line(&[(-3. * k, -7.), (-8. * k, -2.), (-3. * k, 3.)]);
        }
    }
    res.on_hover_text(label)
}
impl Doc {
    pub(in crate::ui) fn selected_index(&self) -> usize {
        let p = self.editor.project();
        p.layers()
            .iter()
            .position(|l| l.id == p.workspace.selected)
            .unwrap_or(0)
    }
    pub(in crate::ui) fn layers(&mut self, ui: &mut Ui) {
        if !self.painting {
            self.thumbs
                .update(ui.ctx(), self.editor.project(), self.revision);
        }
        let compact = ui.available_height() < 230.;
        if compact {
            ui.spacing_mut().interact_size.y = 22.;
            ui.spacing_mut().button_padding.y = 1.;
        }
        ui.spacing_mut().item_spacing.y = if compact { 1. } else { 3. };
        let heading = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let label = ui.label("レイヤーの不透明度");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let add = icon(ui, Icon::Add, "レイヤーを追加", true);
                    #[cfg(feature = "replay")]
                    replay::mark("add", &add);
                    if add.clicked() {
                        if self.screen_id() == "scene" {
                            self.add_drawing_layer(false);
                        } else {
                            self.add_layer();
                        }
                    }
                    let p = self.editor.project();
                    if p.layers().len() > 1 {
                        let label = format!("『{}』を削除", p.layers()[self.selected_index()].name);
                        if icon(ui, Icon::Remove, &label, true).clicked() {
                            self.edit(Edit::Delete);
                        }
                    }
                });
                label.id
            })
            .inner;
        let i = self.selected_index();
        let l = &self.editor.project().layers()[i];
        let opacity = l.uid().at("opacity");
        let driven = motion::driven(self.editor.project(), &opacity);
        let mut alpha = self.opacity.unwrap_or_else(|| {
            self.editor
                .project()
                .opacity(l, self.editor.project().workspace.time)
        });
        if driven
            && let Some(value) = self
                .rows_for(vec![opacity.0])
                .into_iter()
                .find(|row| row.field.name == "opacity")
                .and_then(|row| row.value.number().ok())
        {
            alpha = value.round() as u8;
        }
        ui.spacing_mut().slider_width = (ui.available_width() - 75.).clamp(40., 160.);
        if percent_slider(ui, &mut alpha, Some(heading), "レイヤーの不透明度") && !self.cancelled
        {
            if driven {
                let op =
                    theo_core::Op::Set(opacity.clone(), theo_core::Value::Number(alpha.into()));
                nodes::correct(self, &[op], ui.input(|i| i.pointer.primary_down()));
            } else {
                self.opacity = Some(alpha);
                self.refresh = true;
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.cancelled = false;
            self.commit_opacity();
        }
        nodes::button(self, ui, opacity);
        ui.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical().id_salt("rows").show(ui, |ui| {
            let p = self.editor.project();
            let n = p.layers().len();
            let row_h = if compact { 31. } else { 37. };
            let top = ui.cursor().top();
            let mut lock = None;
            let mut select = None;
            let mut toggle = None;
            let mut edit = None;
            let mut commit = false;
            let mut rename = None;
            for (i, l) in p.layers().iter().enumerate().rev() {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
                let selected = p.workspace.selected == l.id;
                if selected && self.reveal {
                    ui.scroll_to_rect(rect, None);
                    self.reveal = false;
                }
                let painter = ui.painter_at(rect);
                if selected {
                    painter.rect_filled(rect, 0, Color32::from_rgb(255, 229, 202));
                    painter.rect_filled(Rect::from_min_size(rect.min, vec2(3., row_h)), 0, RED);
                }
                painter.hline(
                    rect.x_range(),
                    rect.bottom(),
                    Stroke::new(1., Color32::from_gray(181)),
                );
                let at = rect.left_center();
                let eye_name = format!(
                    "『{}』を{}",
                    l.name,
                    if motion::visible(p, l.id, l.visible) {
                        "隠す"
                    } else {
                        "表示"
                    }
                );
                let mut area = ui.new_child(
                    UiBuilder::new()
                        .id_salt(("eye", l.id))
                        .max_rect(Rect::from_center_size(at + vec2(18., 0.), vec2(27., 26.))),
                );
                let eye = icon(
                    &mut area,
                    Icon::Eye(motion::visible(p, l.id, l.visible)),
                    &eye_name,
                    true,
                );
                #[cfg(feature = "replay")]
                {
                    replay::mark(&format!("eye{}", l.id), &eye);
                    if selected {
                        replay::mark("visible", &eye);
                    }
                }
                if eye.clicked() {
                    toggle = Some(l.id);
                }
                let mut lock_ui = ui.new_child(
                    UiBuilder::new()
                        .id_salt(("lock", l.id))
                        .max_rect(Rect::from_center_size(at + vec2(45., 0.), vec2(27., 26.))),
                );
                if icon(
                    &mut lock_ui,
                    Icon::Lock(l.fixed),
                    &format!(
                        "『{}』の固定{}",
                        l.name,
                        if l.fixed { "を解除" } else { "" }
                    ),
                    true,
                )
                .clicked()
                {
                    lock = Some((l.uid(), !l.fixed));
                }
                let thumb = Rect::from_center_size(at + vec2(78., 0.), vec2(36., 24.));
                painter.rect_filled(thumb, 1, Color32::WHITE);
                if matches!(l.content, theo_core::Content::Scene3D) {
                    let c = thumb.center();
                    let top = c - vec2(0., 9.);
                    let left = c - vec2(8., 4.);
                    let right = c + vec2(8., -4.);
                    let side = vec2(0., 10.);
                    let edge = Stroke::new(1.3, DARK);
                    painter.add(Shape::closed_line(
                        vec![top, right, right + side, c + side, left + side, left],
                        edge,
                    ));
                    for corner in [left, right, c + side] {
                        painter.line_segment([c, corner], edge);
                    }
                } else if let Some(image) = self.thumbs.images.get(&l.id) {
                    // 透明な所に中間色を敷き、白い光も黒い線も見分けられるようにする。
                    painter.rect_filled(thumb, 1, Color32::from_gray(112));
                    painter.image(
                        image.id(),
                        thumb,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                } else {
                    for x in [-6., 0., 6.] {
                        painter.circle_filled(thumb.center() + vec2(x, 0.), 1.5, DARK);
                    }
                }
                painter.rect_stroke(
                    thumb,
                    1,
                    Stroke::new(1., Color32::from_gray(146)),
                    StrokeKind::Inside,
                );
                let name_rect =
                    Rect::from_min_max(rect.min + vec2(100., 4.), rect.max - vec2(4., 4.));
                if selected && self.renaming {
                    let response = ui.place(
                        name_rect,
                        TextEdit::singleline(&mut self.rename)
                            .id(Id::unique("rename"))
                            .align(Align2::LEFT_CENTER),
                    );
                    ui.ctx()
                        .accesskit_node_builder(response.id, |n| n.set_label("レイヤー名"));
                    if self.focus_name || self.composing {
                        response.request_focus();
                        self.focus_name = false;
                    } else if response.lost_focus() || response.clicked_elsewhere() {
                        commit = true;
                    }
                } else {
                    let hit = ui.interact(
                        Rect::from_min_max(rect.min + vec2(59., 0.), rect.max),
                        ui.scope_id().with(("row", l.id)),
                        Sense::click_and_drag(),
                    );
                    hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &l.name));
                    #[cfg(feature = "replay")]
                    {
                        replay::mark(&format!("row{}", l.id), &hit);
                        if selected {
                            replay::mark("row", &hit);
                        }
                    }
                    if selected {
                        hit.context_menu(|ui| {
                            if ui.button("このレイヤーの案を頼む").clicked() {
                                self.state.compare.ask.open = true;
                                ui.close();
                            }
                        });
                    }
                    if (hit.double_clicked() || hit.triple_clicked())
                        && hit
                            .interact_pointer_pos()
                            .is_some_and(|pos| name_rect.contains(pos))
                    {
                        select = Some(l.id);
                        rename = Some(l.name.clone());
                    } else if hit.clicked() {
                        select = Some(l.id);
                    }
                    if hit.drag_started() {
                        self.drag_layer = Some(i);
                    }
                    if name_rect.is_positive() {
                        painter.with_clip_rect(name_rect).text(
                            name_rect.left_center(),
                            Align2::LEFT_CENTER,
                            fitted(ui, &l.name, name_rect.width(), 13.),
                            FontId::proportional(13.),
                            DARK,
                        );
                    }
                    hit.on_hover_text(&l.name);
                }
            }
            if let Some(src) = self.drag_layer
                && src < n
                && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            {
                let clip = ui.clip_rect();
                if clip.height() < 3. {
                    self.drag_layer = None;
                    return;
                }
                let slot = ((pos.y - top) / row_h).round().clamp(0., n as f32) as usize;
                let dest = n - slot;
                let dest = dest - usize::from(src < dest);
                ui.painter().hline(
                    clip.x_range(),
                    (top + row_h * slot as f32).clamp(clip.top() + 1., clip.bottom() - 1.),
                    Stroke::new(2., RED),
                );
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if ui.input(|i| i.pointer.primary_released()) {
                    self.drag_layer = None;
                    if clip.expand(4.).contains(pos)
                        && pos.y <= top + row_h * n as f32 + 4.
                        && src != dest
                    {
                        select = Some(p.layers()[src].id);
                        edit = Some(Edit::Move(dest));
                    }
                } else if !ui.input(|i| i.pointer.primary_down()) {
                    self.drag_layer = None;
                } else {
                    let dy = if pos.y < clip.top() + 19. {
                        10.
                    } else if pos.y > clip.bottom() - 19. {
                        -10.
                    } else {
                        0.
                    };
                    if dy != 0. {
                        ui.scroll_with_delta_animation(
                            vec2(0., dy),
                            style::ScrollAnimation::none(),
                        );
                        ui.ctx().request_repaint();
                    }
                }
            }
            if p.layers()
                .iter()
                .any(|l| l.stage == p.selected_stage() && l.content == theo_core::Content::Scene3D)
            {
                ui.separator();
                scene::tree(self, ui);
            }
            if let Some((id, fixed)) = lock {
                self.apply_ops(vec![theo_core::Op::Set(
                    id.at("fixed"),
                    theo_core::Value::Bool(fixed),
                )]);
            }
            if commit {
                self.commit_name();
            }
            if let Some(id) = toggle {
                self.toggle(id);
            }
            if let Some(id) = select {
                if self.hidden.take().is_some() {
                    self.error.clear();
                }
                self.select([theo_core::Id(theo_core::Kind::Layer, id)]);
                self.state.groups.clear();
                if matches!(self.screen_id(), "canvas" | "scene") {
                    self.state.screen = matches!(
                        self.displayed().layers()[self.selected_index()].content,
                        theo_core::Content::Scene3D
                    )
                    .then_some("scene");
                }
            }
            if let Some(name) = rename {
                self.rename = name;
                self.renaming = true;
                self.focus_name = true;
                ui.ctx().request_repaint();
            }
            if let Some(action) = edit {
                self.edit(action);
            }
        });
    }
}
