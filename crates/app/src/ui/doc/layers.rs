use super::*;

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Add,
    Remove,
    Eye(bool),
    Undo,
    Redo,
}
pub(super) fn icon(ui: &mut Ui, kind: Icon, label: &str, enabled: bool) -> Response {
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
        self.drawing_settings(ui);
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
                        self.add_layer();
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
        let mut alpha = self.opacity.unwrap_or_else(|| {
            self.editor
                .project()
                .opacity(l, self.editor.project().workspace.time)
        });
        ui.spacing_mut().slider_width = (ui.available_width() - 75.).clamp(40., 160.);
        if percent_slider(ui, &mut alpha, Some(heading), "レイヤーの不透明度") && !self.cancelled
        {
            self.opacity = Some(alpha);
            self.refresh = true;
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.cancelled = false;
            self.commit_opacity();
        }
        ui.spacing_mut().item_spacing.y = 0.;
        ScrollArea::vertical().id_salt("rows").show(ui, |ui| {
            let p = self.editor.project();
            let n = p.layers().len();
            let row_h = if compact { 31. } else { 37. };
            let top = ui.cursor().top();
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
                let thumb = Rect::from_center_size(at + vec2(59., 0.), vec2(48., 28.));
                painter.rect_filled(thumb, 1, Color32::WHITE);
                if let Some(image) = self.thumbs.images.get(&l.id) {
                    painter.image(
                        image.id(),
                        thumb,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
                painter.rect_stroke(
                    thumb,
                    1,
                    Stroke::new(1., Color32::from_gray(146)),
                    StrokeKind::Inside,
                );
                let name_rect =
                    Rect::from_min_max(rect.min + vec2(89., 4.), rect.max - vec2(4., 4.));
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
                        Rect::from_min_max(rect.min + vec2(33., 0.), rect.max),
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
                    if clip.expand(4.).contains(pos) && src != dest {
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
