use super::*;

#[derive(Clone, Copy)]
pub(in crate::ui) enum Icon {
    Eye(bool),
    Lock(bool),
    Fit,
    Full,
    New,
    Folder,
    Clip,
    Mask,
    Duplicate,
    Trash,
    Undo,
    Redo,
}
pub(in crate::ui) fn icon(ui: &mut Ui, kind: Icon, label: &str, enabled: bool) -> Response {
    let (r, res) = ui.allocate_exact_size(
        vec2(
            if matches!(
                kind,
                Icon::New | Icon::Folder | Icon::Clip | Icon::Mask | Icon::Duplicate | Icon::Trash
            ) {
                ((ui.max_rect().width() - 58.) / 6.).clamp(15., 27.)
            } else {
                27.
            },
            26.,
        ),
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
        Icon::Full => {
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    line(&[(4. * x, 8. * y), (9. * x, 8. * y), (9. * x, 3. * y)]);
                }
            }
        }
        Icon::Fit => {
            painter.rect_stroke(
                Rect::from_center_size(c, vec2(19., 15.)),
                1,
                pen,
                StrokeKind::Inside,
            );
            line(&[(-8., 4.), (-3., -2.), (1., 2.), (4., -1.), (8., 4.)]);
            painter.circle_filled(c + vec2(4., -4.), 1.5, color);
        }
        Icon::New => {
            line(&[
                (-7., -8.),
                (3., -8.),
                (7., -4.),
                (7., 8.),
                (-7., 8.),
                (-7., -8.),
            ]);
            line(&[(-4., 1.), (4., 1.)]);
            line(&[(0., -3.), (0., 5.)]);
        }
        Icon::Folder => line(&[
            (-8., -6.),
            (-2., -6.),
            (0., -3.),
            (8., -3.),
            (8., 7.),
            (-8., 7.),
            (-8., -6.),
        ]),
        Icon::Clip => {
            line(&[(6., -7.), (6., 1.), (-4., 1.), (0., -3.)]);
            line(&[(-4., 1.), (0., 5.)]);
            line(&[(-8., 8.), (8., 8.)]);
        }
        Icon::Mask => {
            painter.rect_stroke(
                Rect::from_center_size(c, vec2(17., 14.)),
                1,
                pen,
                StrokeKind::Inside,
            );
            painter.circle_filled(c, 4., color);
        }
        Icon::Duplicate => {
            line(&[(-4., 4.), (-8., 4.), (-8., -8.), (4., -8.), (4., -4.)]);
            line(&[(-3., -3.), (8., -3.), (8., 9.), (-3., 9.), (-3., -3.)]);
        }
        Icon::Trash => {
            line(&[(-8., -5.), (8., -5.)]);
            line(&[(-3., -5.), (-3., -8.), (3., -8.), (3., -5.)]);
            line(&[(-6., -5.), (-5., 8.), (5., 8.), (6., -5.)]);
            for x in [-2., 2.] {
                line(&[(x, -2.), (x, 5.)]);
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
    /// 打っている途中の文字などの下書きは、作品より層が少ないことがある。
    pub(in crate::ui) fn displayed_index(&self) -> usize {
        let selected = self.editor.project().workspace.selected;
        self.displayed()
            .layers()
            .iter()
            .position(|l| l.id == selected)
            .unwrap_or(0)
    }
    pub(in crate::ui) fn layers(&mut self, ui: &mut Ui) {
        self.whole(|d| d.layer_list(ui))
    }
    fn layer_list(&mut self, ui: &mut Ui) {
        if !self.painting {
            self.thumbs
                .update(ui.ctx(), self.editor.project(), self.revision);
        }
        let objects = scene::selected(self);
        let drawing = self.painting_surface();
        let compact = !objects.is_empty() || ui.available_height() < 290.;
        if compact {
            ui.spacing_mut().interact_size.y = 24.;
            ui.spacing_mut().button_padding.y = 1.;
        }
        ui.spacing_mut().item_spacing.y = if compact { 1. } else { 3. };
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
        let changed = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                self.layer_mix(ui);
                let title = ui
                    .add(Label::new(RichText::new("不透明度").size(11.)).sense(Sense::click()))
                    .on_hover_text("計算で動かす");
                ui.ctx()
                    .accesskit_node_builder(title.id, |n| n.set_value("レイヤーの不透明度"));
                if title.clicked() {
                    nodes::open_target(self, opacity.clone());
                }
                ui.spacing_mut().slider_width = (ui.available_width() - 45.).clamp(16., 160.);
                percent_slider(ui, &mut alpha, None, "レイヤーの不透明度")
            })
            .inner;
        if changed && !self.cancelled {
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
        ui.spacing_mut().item_spacing.y = 0.;
        ui.spacing_mut().scroll.dormant_handle_opacity = 0.85;
        ui.spacing_mut().scroll.floating_width = 4.;
        let row_h = 28.;
        let height = (ui.available_height() - 28.).max(1.);
        let rows = ScrollArea::vertical()
            .id_salt("rows")
            .animated(false)
            .auto_shrink([false, false])
            .min_scrolled_height(0.)
            .max_height(height);
        let viewport = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), height));
        let _rows = rows.show(ui, |ui| {
            let n = self.editor.project().layers().len();
            let top = ui.cursor().top();
            let mut lock = None;
            let mut select = None;
            let mut toggle = None;
            let mut edit = None;
            let mut commit = false;
            let mut rename = None;
            let mut context = None;
            let mut drop_target = None;
            let mut boundaries = vec![top];
            let mut visible_rows = Vec::new();
            let mut shown = false;
            let mut row = |d: &mut Doc,
                           ui: &mut Ui,
                           i: usize,
                           depth: usize,
                           scene_layer: bool,
                           select: &mut Option<u64>| {
                let p = d.editor.project();
                let l = &p.layers()[i];
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
                visible_rows.push((i, rect, depth));
                let selected = p.workspace.selected == l.id;
                if selected && d.reveal && objects.is_empty() {
                    ui.scroll_to_rect(rect, None);
                    d.reveal = false;
                }
                let painter = ui.painter_at(rect);
                // 立体の表面に描く間は、描き込まれる行を示す。
                if (selected || d.selection().contains(&l.uid())) && objects.is_empty()
                    || selected && drawing
                {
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
                let narrow =
                    rect.width() < 145. && !matches!(l.content, theo_core::Content::Scene3D);
                let indent = (depth.min(5) as f32 * 12.).min((rect.width() - 148.).max(0.));
                let at = at + vec2(indent, 0.);
                let thumb = if narrow {
                    Rect::from_center_size(at + vec2(72., 0.), vec2(24., 16.))
                } else {
                    Rect::from_center_size(at + vec2(78., 0.), vec2(36., 24.))
                };
                painter.rect_filled(thumb, 1, Color32::WHITE);
                if matches!(l.content, theo_core::Content::Scene3D) {
                    let c = if scene_layer {
                        scene_marks(thumb).1.center()
                    } else {
                        thumb.center()
                    };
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
                } else if let Some(image) = d.thumbs.images.get(&if l.is_reel() {
                    let now = p.workspace.time;
                    let all = p.pictures(l.uid());
                    let shown = all.iter().find(|x| p.shown_at(x, now)).or(all.first());
                    shown.map_or(l.id, |x| x.id)
                } else {
                    l.id
                }) {
                    for y in 0..(thumb.height() / 4.).ceil() as i32 {
                        for x in 0..(thumb.width() / 4.).ceil() as i32 {
                            let cell = Rect::from_min_size(
                                thumb.min + vec2(x as f32, y as f32) * 4.,
                                Vec2::splat(4.),
                            );
                            painter.rect_filled(
                                cell.intersect(thumb),
                                0,
                                Color32::from_gray(if (x + y) % 2 == 0 { 154 } else { 213 }),
                            );
                        }
                    }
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
                let mark = if l.extra.contains_key("psdMissing") {
                    Some("元のファイルにないレイヤー")
                } else {
                    l.extra
                        .get("psdMark")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                };
                let badge = pos2(rect.right() - 9., rect.center().y);
                let name_rect = Rect::from_min_max(
                    pos2(thumb.right() + 4., rect.top() + 4.),
                    rect.max - vec2(if mark.is_some() { 17. } else { 4. }, 4.),
                );
                if selected && d.renaming {
                    let response = ui.place(
                        name_rect,
                        TextEdit::singleline(&mut d.rename)
                            .id(Id::unique("rename"))
                            .align(Align2::LEFT_CENTER),
                    );
                    #[cfg(feature = "replay")]
                    crate::ui::replay::field("層名", &response, &d.rename);
                    ui.ctx()
                        .accesskit_node_builder(response.id, |n| n.set_label("レイヤー名"));
                    if d.focus_name || d.composing {
                        response.request_focus();
                        d.focus_name = false;
                    } else if response.lost_focus() || response.clicked_elsewhere() {
                        commit = true;
                    }
                } else {
                    let hit = ui.interact(
                        Rect::from_min_max(
                            rect.min + vec2(if scene_layer { 98. } else { 59. + indent }, 0.),
                            rect.max,
                        ),
                        ui.scope_id().with(("row", l.id)),
                        Sense::click_and_drag(),
                    );
                    #[cfg(test)]
                    ui.data_mut(|data| {
                        data.insert_temp(Id::unique(("layer-name", l.id)), (rect, name_rect))
                    });
                    hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &l.name));
                    #[cfg(feature = "replay")]
                    {
                        replay::mark(&format!("row{}", l.id), &hit);
                        if selected {
                            replay::mark("row", &hit);
                        }
                    }
                    if hit.contains_pointer() {
                        drop_target = Some((hit.clone(), l.id));
                    }
                    if hit.secondary_clicked() || (selected && context.is_none()) {
                        context = Some(hit.clone());
                    }
                    if (hit.double_clicked() || hit.triple_clicked())
                        && hit
                            .interact_pointer_pos()
                            .is_some_and(|pos| name_rect.contains(pos))
                    {
                        *select = Some(l.id);
                        rename = Some(l.name.clone());
                    } else if hit.clicked()
                        || (hit.secondary_clicked() && !d.selection().contains(&l.uid()))
                    {
                        *select = Some(l.id);
                    }
                    if hit.drag_started() {
                        d.drag_layer = Some(i);
                    }
                    if name_rect.is_positive() {
                        painter.with_clip_rect(name_rect).text(
                            name_rect.left_center(),
                            Align2::LEFT_CENTER,
                            fitted(ui, layer_label(&l.name, narrow), name_rect.width(), 13.),
                            FontId::proportional(13.),
                            DARK,
                        );
                    }
                    if let Some(label) = mark {
                        painter.circle_filled(badge, 5., Color32::from_rgb(161, 89, 20));
                        painter.text(
                            badge,
                            Align2::CENTER_CENTER,
                            "!",
                            FontId::proportional(9.),
                            Color32::WHITE,
                        );
                        if ui
                            .input(|i| i.pointer.hover_pos())
                            .is_some_and(|p| p.distance(badge) <= 8.)
                        {
                            hit.on_hover_text(label);
                        } else {
                            hit.on_hover_text(&l.name);
                        }
                    } else {
                        hit.on_hover_text(&l.name);
                    }
                }
                thumb
            };
            for i in (0..n).rev() {
                let p = self.editor.project();
                let l = &p.layers()[i];
                if l.stage != p.selected_stage()
                    || drawing::face::backing(p, l)
                    // 一枚ずつの絵は、時間の欄の帯に並べる。
                    || p.reel_of(l).is_some()
                    || (l.stage == p.selected_stage()
                        && l.values
                            .get("follow")
                            .and_then(theo_core::Value::id)
                            .is_some_and(|target| p.item(target).is_ok())
                        && p.layers_in(l.stage)
                            .any(|v| v.content == theo_core::Content::Scene3D))
                {
                    boundaries.push(ui.cursor().top());
                    continue;
                }
                let scene_layer = !shown
                    && l.stage == p.selected_stage()
                    && l.content == theo_core::Content::Scene3D;
                let thumb = row(self, ui, i, 0, scene_layer, &mut select);
                let p = self.editor.project();
                let l = &p.layers()[i];
                let painter = ui.painter();
                if scene_layer {
                    shown = true;
                    let key = ui.scope_id().with(("fold", l.id));
                    let mut folded = ui.data(|m| m.get_temp::<bool>(key).unwrap_or(false));
                    if !objects.is_empty() && scene::needs_reveal(self) {
                        folded = false;
                    }
                    let arrow = ui.interact(thumb, key, Sense::click());
                    let label = if folded {
                        "物を開く"
                    } else {
                        "物を閉じる"
                    };
                    arrow.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
                    if arrow.on_hover_text(label).clicked() {
                        folded = !folded;
                        if folded && !objects.is_empty() {
                            select = Some(l.id);
                        }
                    }
                    ui.data_mut(|m| m.insert_temp(key, folded));
                    let c = scene_marks(thumb).0.center();
                    let points = if folded {
                        [vec2(-2., -4.), vec2(2., 0.), vec2(-2., 4.)]
                    } else {
                        [vec2(-4., -2.), vec2(0., 2.), vec2(4., -2.)]
                    };
                    painter.add(Shape::line(
                        points.map(|v| c + v).to_vec(),
                        Stroke::new(1.5, DARK),
                    ));
                    if !folded {
                        if !objects.is_empty() {
                            self.reveal = false;
                        }
                        let layer_id = l.id;
                        scene::tree(self, ui, row_h, layer_id, |d, ui, i, depth| {
                            row(d, ui, i, depth, false, &mut select);
                        });
                    }
                }
                boundaries.push(ui.cursor().top());
            }
            if let Some(src) = self.drag_layer
                && src < n
                && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
            {
                let clip = ui.clip_rect().intersect(viewport);
                if clip.height() < 3. {
                    self.drag_layer = None;
                    return;
                }
                // 子の物が並んでも、親行の下半分で層全体の下に置ける。
                let slot = boundaries[..n]
                    .iter()
                    .take_while(|&&top| pos.y >= top + row_h * 0.5)
                    .count();
                let (dest, guide) = visible_rows
                    .iter()
                    .find(|(_, rect, depth)| *depth > 0 && rect.contains(pos))
                    .map_or((n - slot, boundaries[slot]), |&(index, rect, _)| {
                        if pos.y < rect.center().y {
                            (index + 1, rect.top())
                        } else {
                            (index, rect.bottom())
                        }
                    });
                let dest = dest - usize::from(src < dest);
                ui.painter().hline(
                    clip.x_range(),
                    guide.clamp(clip.top() + 1., clip.bottom() - 1.),
                    Stroke::new(2., RED),
                );
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if ui.input(|i| i.pointer.primary_released()) {
                    self.drag_layer = None;
                    if self.rect.contains(pos)
                        && self.follow_image.contains(pos)
                        && matches!(self.screen_id(), "canvas" | "scene")
                    {
                        let id = self.editor.project().layers()[src].id;
                        if let Err(e) =
                            self.follow_at(id, self.follow_xy(self.follow_image, pos), None)
                        {
                            self.error = e;
                        }
                    } else if clip.expand(4.).contains(pos) && src != dest {
                        select = Some(self.editor.project().layers()[src].id);
                        edit = Some(Edit::Move(dest));
                    }
                } else if !ui.input(|i| i.pointer.primary_down()) {
                    self.drag_layer = None;
                } else {
                    let edge = row_h.min(clip.height() * 0.5);
                    let dy = if pos.y < clip.top() + edge {
                        10.
                    } else if pos.y > clip.bottom() - edge {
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
                let item = theo_core::Id(theo_core::Kind::Layer, id);
                if ui.input(|i| i.modifiers.shift || i.modifiers.command)
                    && !ui.input(|i| i.pointer.secondary_clicked())
                {
                    let mut ids = self.selection();
                    ids.retain(|x| x.0 == theo_core::Kind::Layer);
                    if ids.contains(&item) && ids.len() > 1 {
                        ids.retain(|x| *x != item)
                    } else {
                        ids.insert(0, item)
                    }
                    self.select(ids);
                } else {
                    self.select([item]);
                    // 行を選んだ時は、描いた形の一つではなくレイヤー全体を動かす。
                    self.state.drawing.selected = None;
                    self.state.drawing.also_selected.clear();
                }
                self.state.groups.clear();
                self.reveal = true;
                if matches!(self.screen_id(), "canvas" | "scene") {
                    self.state.screen = matches!(
                        self.displayed().layers()[self.displayed_index()].content,
                        theo_core::Content::Scene3D
                    )
                    .then_some("scene");
                }
            }
            if let Some((hit, id)) = drop_target {
                calculations::drop_on(self, ui, &hit, theo_core::Id(theo_core::Kind::Layer, id));
            }
            if let Some(hit) = context {
                Popup::context_menu(&hit)
                    .id(Id::unique("layer-actions"))
                    .show(|ui| self.layer_actions(ui));
            }
            if let Some(name) = rename {
                self.rename_target = self.editor.project().workspace.selected;
                self.rename = name;
                self.renaming = true;
                self.focus_name = true;
                ui.ctx().request_repaint();
            }
            if let Some(action) = edit {
                self.edit(action);
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            ui.spacing_mut().button_padding.x = 1.;
            let new = icon(ui, Icon::New, "新しいレイヤー", true);
            #[cfg(feature = "replay")]
            replay::mark("新しいレイヤー", &new);
            if new.clicked() {
                self.new_paint_layer(false);
            }
            let add = ui
                .add(Button::new("▼").small().frame_when_inactive(false))
                .accessible_name("追加するレイヤーを選ぶ")
                .on_hover_text("追加するレイヤーを選ぶ");
            #[cfg(feature = "replay")]
            replay::mark("layer-add-menu", &add);
            Popup::menu(&add)
                .id(Id::unique("layer-types"))
                .show(|ui| self.layer_add_menu(ui));
            let objects_chosen = self.screen_id() == "scene" && !scene::roots(self).is_empty();
            for (kind, action) in [
                (Icon::Folder, drawing::LayerAction::Folder),
                (Icon::Clip, drawing::LayerAction::Clip),
                (Icon::Mask, drawing::LayerAction::Mask),
            ] {
                // 立体の物を選んでいる間は、同じ並びのボタンがその物に効く。
                if objects_chosen && matches!(action, drawing::LayerAction::Folder) {
                    let enabled = scene::can_group(self, false);
                    let hint = bindings::hint(ui.ctx(), "グループにする", "group");
                    if icon(ui, kind, &hint, enabled).clicked() && enabled {
                        scene::group(self, false);
                    }
                    continue;
                }
                let enabled = self.layer_enabled(action);
                if icon(ui, kind, self.layer_action_name(action), enabled).clicked() && enabled {
                    self.run_layer_action(action);
                }
            }
            self.layer_shortcuts(ui);
            let more = ui
                .add(Button::new("…").frame_when_inactive(false))
                .accessible_name("選択したレイヤーを編集")
                .on_hover_text("選択したレイヤーを編集");
            Popup::menu(&more)
                .id(Id::unique("layer-more"))
                .show(|ui| self.layer_actions(ui));
        });
        #[cfg(test)]
        {
            self.layer_rows_rect = _rows.inner_rect;
        }
    }
}

fn scene_marks(thumb: Rect) -> (Rect, Rect) {
    let left = thumb.left_center();
    (
        Rect::from_center_size(left + vec2(7., 0.), Vec2::splat(10.)),
        Rect::from_center_size(left + vec2(24., 0.), vec2(18., 22.)),
    )
}

#[test]
fn scene_arrow_and_cube_are_separate_inside_thumbnail() {
    let thumb = Rect::from_min_size(Pos2::ZERO, vec2(36., 24.));
    let (arrow, cube) = scene_marks(thumb);
    assert!(thumb.contains_rect(arrow) && thumb.contains_rect(cube));
    assert!(arrow.right() < cube.left());
}

fn layer_label(name: &str, narrow: bool) -> &str {
    if narrow
        && let Some(number) = name.strip_prefix("レイヤー")
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        return number;
    }
    name
}

#[test]
fn narrow_layer_numbers() {
    assert_eq!(layer_label("レイヤー12", true), "12");
    assert_eq!(layer_label("レイヤー12", false), "レイヤー12");
    assert_eq!(layer_label("レイヤーの光", true), "レイヤーの光");
    assert_eq!(layer_label("レイヤー", true), "レイヤー");
}
