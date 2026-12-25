use super::*;
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use std::collections::VecDeque;
use storage::{Mode, Receipt, Writer};
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Tab {
    Tools,
    Canvas,
    Settings,
    Layers,
}
impl Tab {
    fn name(self) -> &'static str {
        match self {
            Self::Canvas => "作品",
            Self::Tools => "道具",
            Self::Settings => "設定",
            Self::Layers => "レイヤー",
        }
    }
}
fn pane_name(dock: &DockState<Tab>, path: egui_dock::NodePath) -> String {
    if let Some(tabs) = dock[path].tabs() {
        return tabs.iter().map(|t| t.name()).collect::<Vec<_>>().join("・");
    }
    format!(
        "{}・{}",
        pane_name(dock, path.left_node()),
        pane_name(dock, path.right_node())
    )
}
fn name_splitters(ui: &Ui, dock: &DockState<Tab>) {
    let ctx = ui.ctx();
    let Some(children) =
        ctx.accesskit_node_builder(ui.unique_id(), |node| node.children().to_vec())
    else {
        return;
    };
    // egui_dock 0.23 は親ノード順に境界を生成するが、Response を公開しない。
    let mut splits = dock.iter_all_nodes().filter(|(p, n)| {
        n.is_parent()
            && !(n.is_vertical()
                && (dock[p.left_node()].is_collapsed() || dock[p.right_node()].is_collapsed()))
    });
    for child in children {
        // この ID は egui がこの Ui の子に割り当てたハッシュの復元に限る。
        let id = unsafe { Id::from_high_entropy_bits(child.0) };
        ctx.accesskit_node_builder(id, |node| {
            if node.role() == Role::Splitter
                && !node.is_hidden()
                && let Some((p, n)) = splits.next()
            {
                let side = if dock[p.left_node()].is_leaf() {
                    p.left_node()
                } else {
                    p.right_node()
                };
                let dimension = if n.is_horizontal() { "幅" } else { "高さ" };
                node.set_label(format!("{}の{}を変える", pane_name(dock, side), dimension));
            }
        });
    }
}
fn initial() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Canvas]);
    let tree = dock.main_surface_mut();
    let [work, _] = tree.split_left(NodeIndex::root(), 0.05, vec![Tab::Tools]);
    let [_, side] = tree.split_right(work, 0.755, vec![Tab::Settings]);
    tree.split_below(side, 0.49, vec![Tab::Layers]);
    dock
}
pub(super) struct Doc {
    pub path: PathBuf,
    pub editor: Editor,
    pub(super) dock: DockState<Tab>,
    pub solo: bool,
    pub dirty: bool,
    pub checkpoint: Project,
    pub continued: bool,
    pub failed: bool,
    pub conflict: bool,
    pub status: String,
    pub refresh: bool,
    pub hand: bool,
    pub painting: bool,
    pub rect: Rect,
    #[cfg(test)]
    pub tools_rect: Rect,
    pub texture: Option<TextureId>,
    pub error: String,
    writer: Writer,
    pending: VecDeque<(Mode, u64, Receipt, Option<Project>)>,
    revision: u64,
    pub needs_write: bool,
    pub saved: bool,

    pressure: Option<f32>,
    panning: bool,
    fit: bool,
    rename: String,
    pub(super) opacity: Option<u8>,
    cancelled: bool,
}
impl Doc {
    pub fn new(path: PathBuf, p: Project, recovered: bool) -> Self {
        let writer = Writer::new(path.clone());
        Self::with_writer(path, p, recovered, writer)
    }
    pub fn with_writer(path: PathBuf, p: Project, recovered: bool, writer: Writer) -> Self {
        let layout = &p.workspace.layout;
        let hand = layout["hand"].as_bool().unwrap_or(false);
        let dock =
            serde_json::from_value::<DockState<Tab>>(layout.get("dock").unwrap_or(layout).clone())
                .ok()
                .filter(|d| d.find_tab(&Tab::Canvas).is_some())
                .unwrap_or_else(initial);
        Self {
            writer,
            conflict: false,
            path,
            checkpoint: p.clone(),
            continued: recovered,
            failed: false,
            status: String::new(),
            editor: Editor::new(p),
            dock,
            solo: false,
            dirty: recovered,
            refresh: true,
            hand,
            painting: false,
            rect: Rect::NOTHING,
            #[cfg(test)]
            tools_rect: Rect::NOTHING,
            texture: None,
            error: String::new(),
            pending: VecDeque::new(),
            revision: 0,
            needs_write: false,
            saved: false,

            pressure: None,
            panning: false,
            fit: false,
            rename: String::new(),
            opacity: None,
            cancelled: false,
        }
    }
    pub fn reset(&mut self) {
        self.dock = initial();
        self.solo = false;
    }
    pub fn fit(&mut self) {
        self.fit = true
    }
    pub fn changed(&mut self) {
        self.rename.clear();
        self.dirty = !self.editor.project().same_art(&self.checkpoint);
        self.continued = true;
        self.revision += 1;
        self.refresh = true;
        self.needs_write = true;
    }
    pub fn restore(&mut self) {
        if !self.dirty || self.waiting() {
            return;
        }
        self.finish_input();
        let mut saved = self.checkpoint.clone();
        let selected = saved.workspace.selected;
        saved.workspace = self.editor.project().workspace.clone();
        if !saved
            .layers()
            .iter()
            .any(|l| l.id == saved.workspace.selected)
        {
            saved.workspace.selected = selected
        }
        self.editor.restore(saved);
        self.changed();
    }
    pub fn history(&mut self, undo: bool) {
        if undo && self.editor.can_undo() {
            self.editor.undo()
        } else if !undo && self.editor.can_redo() {
            self.editor.redo()
        } else {
            return;
        }
        self.changed()
    }
    pub fn edit(&mut self, edit: Edit) {
        match self.editor.edit(edit) {
            Ok(()) => {
                self.rename.clear();
                self.changed()
            }
            Err(e) => self.error = e.into(),
        }
    }
    fn finish_input(&mut self) {
        self.commit_opacity();
        if self.painting {
            self.painting = false;
            if self.editor.finish(false) > 0 {
                self.changed()
            }
        }
        self.commit_name();
        self.editor.workspace().layout = serde_json::json!({"dock":self.dock,"hand":self.hand});
    }
    pub fn write(&mut self, mode: Mode) {
        self.queue(mode, None)
    }
    pub fn flush(&mut self, copy: Option<PathBuf>) {
        self.finish_input();
        let mode = if self.continued || self.waiting() || copy.is_some() {
            Mode::Recovery
        } else {
            Mode::WorkspaceOnly
        };
        self.queue(mode, copy);
    }
    fn queue(&mut self, mode: Mode, copy: Option<PathBuf>) {
        self.finish_input();
        let p = self.editor.project();
        let undo = if mode == Mode::Recovery {
            self.editor.before_restore()
        } else {
            None
        };
        let receipt = self.writer.enqueue(
            p,
            mode,
            undo,
            copy.map(|path| (path, self.checkpoint.clone())),
        );
        self.pending.push_back((
            mode,
            self.revision,
            receipt,
            matches!(mode, Mode::Create | Mode::Save).then(|| p.clone()),
        ));
        self.needs_write = false;
        self.failed = false;
        if mode != Mode::Recovery {
            self.error.clear();
        }
    }
    pub fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }
    pub fn poll(&mut self, ctx: &Context) {
        self.saved = false;
        while let Some((mode, rev, rx, checkpoint)) = self.pending.front() {
            let result = match rx.try_recv() {
                Ok(r) => r,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => Err(std::io::Error::other("書き込みが中断されました")),
            };
            self.conflict = result
                .as_ref()
                .is_err_and(|e| e.to_string() == storage::CONFLICT);
            self.failed = self.conflict || result.is_err() && *mode != Mode::WorkspaceOnly;
            match result {
                Ok(()) => {
                    if *mode != Mode::Recovery || self.error.starts_with("続きを残せません")
                    {
                        self.error.clear();
                    }
                    if let Some(p) = checkpoint {
                        self.checkpoint = p.clone();
                        self.saved = true;
                        self.dirty = !self.editor.project().same_art(p);
                        self.continued = *rev != self.revision;
                    }
                    self.status = match mode {
                        Mode::Save => "この時点を保存しました",
                        Mode::Recovery => "続きを残しました",
                        _ => "",
                    }
                    .into();
                }
                Err(e) => {
                    let what = if *mode == Mode::Recovery {
                        "続きを残せません"
                    } else if *mode == Mode::Create {
                        "作品を作れません"
                    } else if *mode == Mode::WorkspaceOnly {
                        "画面の状態を残せません"
                    } else {
                        "この時点の保存に失敗しました"
                    };
                    self.error = if *mode == Mode::Recovery && self.error.contains("保存に失敗")
                    {
                        format!("この時点の保存に失敗し、続きも残せません。{}", reason(&e))
                    } else {
                        format!("{what}。{}", reason(&e))
                    };
                    if *mode == Mode::Save && self.continued && !self.conflict {
                        self.needs_write = true
                    }
                }
            }
            self.pending.pop_front();
        }
        if self.waiting() {
            ctx.request_repaint_after(Duration::from_millis(20))
        }
    }
    pub fn tool(&mut self, key: Key) {
        self.hand = key == Key::H;
        if !self.hand {
            self.editor.workspace().brush.erase = key == Key::E
        }
    }
    pub fn cancel(&mut self) {
        self.cancelled = true;
        self.opacity = None;
        self.rename.clear();
        self.editor.finish(true);
        self.painting = false;
        self.refresh = true;
    }
    pub fn body(&mut self, ui: &mut Ui) {
        if self.solo {
            self.canvas(ui);
            return;
        }
        let mut dock = std::mem::replace(&mut self.dock, DockState::new(vec![]));
        let mut style = egui_dock::Style::from_egui(ui.style().as_ref());
        style.separator.extra = 63.;
        style.separator.extra_interact_width = 8.;
        style.separator.width = 6.;
        style.separator.color_idle = Color32::from_rgb(147, 144, 136);
        style.tab_bar.bg_fill = PANEL;
        style.tab_bar.corner_radius = CornerRadius::ZERO;
        style.tab.tab_body.bg_fill = PANEL;
        style.tab.tab_body.corner_radius = CornerRadius::ZERO;
        style.tab.tab_body.stroke = Stroke::NONE;
        style.tab.tab_body.inner_margin = Margin::ZERO;
        style.tab_bar.hline_color = Color32::from_rgb(147, 144, 136);
        style.tab.hline_below_active_tab_name = true;
        style.main_surface_border_rounding = CornerRadius::ZERO;
        DockArea::new(&mut dock)
            .style(style)
            .tab_context_menus(false)
            .show_leaf_close_all_buttons(false)
            .show_leaf_collapse_buttons(false)
            .show_inside(ui, self);
        name_splitters(ui, &dock);
        self.dock = dock;
    }
    pub fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.add_space(10.);
            let b = &mut self.editor.workspace().brush;
            ui.label("描画色");
            ui.color_edit_button_srgb(&mut b.color);
            ui.separator();
            let diameter = ui.label("ブラシの太さ");
            let _size = ui
                .add(
                    Slider::new(&mut b.diameter, 1.0..=500.0)
                        .logarithmic(true)
                        .suffix(" px"),
                )
                .labelled_by(diameter.id);
            #[cfg(feature = "replay")]
            replay::mark("size", &_size);
            ui.separator();
            percent(ui, &mut b.opacity, "不透明度");
            ui.separator();
            if ui.button("作品全体を表示").clicked() {
                self.fit()
            }
            if ui.button("配置を初期状態に戻す").clicked() {
                self.reset()
            }
        });
    }
    fn canvas(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.rect = rect;
        let (w, h) = self.editor.project().size();
        // 倍率は作品の1画素に対応する物理画素数。egui の座標だけをポイントに直す。
        let scale = ui.pixels_per_point();
        let size = vec2(w as f32, h as f32) / scale;
        let (pointer, delta, pressed, down, middle, space, wheel, pressure) = ui.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.delta(),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.middle_down(),
                i.key_down(Key::Space),
                i.smooth_scroll_delta.y,
                i.events.iter().rev().find_map(|e| {
                    if let Event::Touch { force, .. } = e {
                        Some(*force)
                    } else {
                        None
                    }
                }),
            )
        });
        if let Some(v) = pressure {
            self.pressure = v
        }
        let inside = response.hovered();
        let pos = pointer.unwrap_or(rect.center());
        let ws = self.editor.workspace();
        if self.fit {
            ws.zoom = ((rect.width() - 40.) / size.x)
                .min((rect.height() - 40.) / size.y)
                .clamp(0.01, 64.);
            ws.pan = [0.; 2];
            self.fit = false
        }
        ws.zoom = ws.zoom.clamp(0.01, 64.);
        let mut pan = Vec2::from(ws.pan);
        if inside && wheel != 0. {
            let next = (ws.zoom * (wheel * 0.003).exp()).clamp(0.01, 64.);
            let anchor = pos - rect.center();
            pan = anchor - (anchor - pan) * (next / ws.zoom);
            ws.zoom = next;
        }
        if inside && (middle || pressed && (space || self.hand)) {
            self.panning = true
        }
        if !down && !middle {
            self.panning = false
        }
        if self.panning {
            pan += delta
        }
        let limit = ((rect.size() + size * ws.zoom) * 0.5 - vec2(12., 12.)).max(Vec2::ZERO);
        ws.pan = pan.clamp(-limit, limit).into();
        let zoom = ws.zoom / scale;
        let extent = size * ws.zoom;
        let origin = rect.center() + Vec2::from(ws.pan) - extent * 0.5;
        let image = Rect::from_min_size((origin * scale).round() / scale, extent);
        let radius = ws.brush.diameter * zoom * 0.5;
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0, Color32::from_rgb(107, 104, 96));
        if !self.editor.project().white {
            let clip = image.intersect(rect);
            let grid = painter.with_clip_rect(clip);
            for y in 0..(clip.height() / 12.).ceil() as i32 {
                for x in 0..(clip.width() / 12.).ceil() as i32 {
                    grid.rect_filled(
                        Rect::from_min_size(
                            clip.min + vec2(x as f32, y as f32) * 12.,
                            Vec2::splat(12.),
                        ),
                        0,
                        Color32::from_gray(if (x + y) % 2 == 0 { 218 } else { 238 }),
                    );
                }
            }
        }
        if let Some(id) = self.texture {
            painter.image(
                id,
                image,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        if inside && !self.hand && !self.panning {
            painter.circle_stroke(pos, radius, Stroke::new(3., Color32::BLACK));
            painter.circle_stroke(pos, radius, Stroke::new(1., Color32::WHITE));
        }
        let point = ((pos - image.min) / zoom).into();
        if inside && pressed && !self.panning && image.contains(pos) {
            self.commit_name();
            match self.editor.begin_pressure(point, self.pressure) {
                Ok(()) => {
                    self.painting = true;
                    self.refresh = true;
                    self.error.clear()
                }
                Err(e) => self.error = e.into(),
            }
        } else if self.painting && pointer.is_some() && delta != Vec2::ZERO {
            if let Err(e) = self.editor.line_pressure(point, self.pressure) {
                self.error = e.into()
            }
            self.refresh = true;
        }
        if !down {
            self.pressure = None;
            if self.painting {
                self.painting = false;
                if self.editor.finish(false) > 0 {
                    self.changed()
                }
            }
        }
        if self.refresh {
            ui.ctx().request_repaint()
        }
    }
    fn layers(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let add = ui.button("レイヤーを追加");
            #[cfg(feature = "replay")]
            replay::mark("add", &add);
            if add.clicked() {
                self.edit(Edit::Add(format!(
                    "レイヤー{}",
                    self.editor.project().layers().len() + 1
                )))
            }
            let p = self.editor.project();
            let i = p
                .layers()
                .iter()
                .position(|l| l.id == p.workspace.selected)
                .unwrap_or(0);
            let n = p.layers().len();
            let name = short(&p.layers()[i].name, 7);
            if i + 1 < n && ui.button(format!("「{name}」を上へ")).clicked() {
                self.edit(Edit::Move(i + 1))
            }
            if i > 0 && {
                let down = ui.button(format!("「{name}」を下へ"));
                #[cfg(feature = "replay")]
                replay::mark("down", &down);
                down.clicked()
            } {
                self.edit(Edit::Move(i - 1))
            }
            if n > 1 && ui.button(format!("「{name}」を削除")).clicked() {
                self.edit(Edit::Delete)
            }
        });
        let p = self.editor.project();
        let id = p.workspace.selected;
        let mut action = None;
        let mut select = None;
        ui.add_space(3.);
        ui.spacing_mut().item_spacing.y = 0.;
        for layer in p.layers().iter().rev() {
            let rect = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 29.));
            if id == layer.id {
                ui.painter()
                    .rect_filled(rect, 0, Color32::from_rgb(255, 230, 205));
            }
            ui.painter().hline(
                rect.x_range(),
                rect.bottom(),
                Stroke::new(1., Color32::from_gray(180)),
            );
            ui.allocate_ui_with_layout(rect.size(), Layout::left_to_right(Align::Center), |ui| {
                ui.visuals_mut().selection.bg_fill = Color32::TRANSPARENT;
                ui.add_space(4.);

                let mut visible = layer.visible;
                let check = ui.checkbox(&mut visible, "表示");
                #[cfg(feature = "replay")]
                if id == layer.id {
                    replay::mark("visible", &check);
                }
                if check
                    .on_hover_text(format!(
                        "「{}」を{}",
                        layer.name,
                        if layer.visible { "隠す" } else { "表示" }
                    ))
                    .changed()
                {
                    select = Some(layer.id);
                    action = Some(Edit::Visible(visible))
                }
                if ui
                    .selectable_label(
                        id == layer.id,
                        RichText::new(short(&layer.name, 11)).color(DARK),
                    )
                    .on_hover_text(&layer.name)
                    .clicked()
                {
                    select = Some(layer.id)
                }
            });
        }
        if let Some(id) = select {
            self.editor.workspace().selected = id;
            self.rename.clear()
        }
        if let Some(a) = action {
            self.edit(a)
        }
    }
    fn commit_name(&mut self) {
        let p = self.editor.project();
        if !self.rename.trim().is_empty()
            && p.layers()
                .iter()
                .any(|l| l.id == p.workspace.selected && l.name != self.rename)
        {
            self.edit(Edit::Rename(self.rename.clone()))
        }
    }
    fn commit_opacity(&mut self) {
        if let Some(v) = self.opacity.take() {
            let p = self.editor.project();
            if p.layers()
                .iter()
                .any(|l| l.id == p.workspace.selected && l.opacity != v)
            {
                self.edit(Edit::Opacity(v));
            }
        }
    }
    fn settings(&mut self, ui: &mut Ui) {
        let p = self.editor.project();
        let Some(l) = p.layers().iter().find(|l| l.id == p.workspace.selected) else {
            return;
        };
        let label = ui.label("レイヤー名");
        if self.rename.is_empty() && !ui.memory(|m| m.has_focus(Id::unique("rename"))) {
            self.rename = l.name.clone()
        }
        let mut alpha = self.opacity.unwrap_or(l.opacity);
        let name = ui
            .add(TextEdit::singleline(&mut self.rename).id(Id::unique("rename")))
            .labelled_by(label.id);
        #[cfg(feature = "replay")]
        replay::mark("rename", &name);
        if name.lost_focus()
            && !ui.input(|i| i.key_pressed(Key::Escape))
            && !self.rename.trim().is_empty()
            && self.rename != l.name
        {
            self.edit(Edit::Rename(self.rename.clone()))
        }
        if percent(ui, &mut alpha, "レイヤーの不透明度") && !self.cancelled {
            self.opacity = Some(alpha);
            self.refresh = true;
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.cancelled = false;
            self.commit_opacity();
        }
        ui.separator();
        let p = self.editor.project();
        let (w, h) = p.size();
        ui.label(format!("作品   {w} × {h} px"));
        ui.label(if p.white {
            "背景   白"
        } else {
            "背景   透明"
        });
    }
}
fn percent(ui: &mut Ui, value: &mut u8, label: &str) -> bool {
    let label = ui.label(label);
    let mut v = (*value as f32 * 100. / 255.).round() as u32;
    if ui
        .add(
            Slider::new(&mut v, 0..=100)
                .update_while_editing(false)
                .suffix("%"),
        )
        .labelled_by(label.id)
        .changed()
    {
        *value = ((v * 255 + 50) / 100) as u8;
        true
    } else {
        false
    }
}
impl TabViewer for Doc {
    type Tab = Tab;
    fn id(&mut self, t: &mut Tab) -> Id {
        Id::unique(("dock", *t as u8))
    }
    fn scroll_bars(&self, t: &Tab) -> [bool; 2] {
        [false, *t != Tab::Canvas]
    }
    fn title(&mut self, tab: &mut Tab) -> WidgetText {
        tab.name().into()
    }
    #[cfg(test)]
    fn on_tab_button(&mut self, t: &mut Tab, r: &Response) {
        if *t == Tab::Tools {
            self.tools_rect = r.rect
        }
    }
    fn is_closeable(&self, t: &Tab) -> bool {
        *t != Tab::Canvas
    }
    fn allowed_in_windows(&self, _: &mut Tab) -> bool {
        false
    }
    fn ui(&mut self, ui: &mut Ui, t: &mut Tab) {
        match t {
            Tab::Canvas => self.canvas(ui),
            Tab::Tools => {
                Frame::new().fill(DARK).inner_margin(5).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.;
                    ui.set_min_height(ui.available_height());
                    for (key, label) in [
                        (Key::B, "ブラシ B"),
                        (Key::E, "消しゴム E"),
                        (Key::H, "移動 H"),
                    ] {
                        let active = if self.hand {
                            key == Key::H
                        } else if self.editor.project().workspace.brush.erase {
                            key == Key::E
                        } else {
                            key == Key::B
                        };
                        let response = ui
                            .add_sized(
                                [ui.available_width().min(42.), 40.],
                                Button::new("")
                                    .fill(if active {
                                        RED
                                    } else {
                                        Color32::from_rgb(66, 66, 63)
                                    })
                                    .stroke(Stroke::new(1., Color32::from_gray(32))),
                            )
                            .on_hover_text(label);
                        let c = response.rect.center() - vec2(2., 2.);
                        let painter = ui.painter();
                        let line = |points: &[(f32, f32)]| {
                            painter.add(Shape::line(
                                points.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
                                Stroke::new(1.4, WHITE),
                            ));
                        };
                        match key {
                            Key::B => {
                                line(&[
                                    (-5., 3.),
                                    (6., -10.),
                                    (9., -9.),
                                    (9., -7.),
                                    (-2., 5.),
                                    (-5., 3.),
                                ]);
                                line(&[(-5., 3.), (-8., 5.), (-10., 10.), (-4., 9.), (-2., 5.)]);
                            }
                            Key::E => {
                                line(&[
                                    (-10., 4.),
                                    (2., -9.),
                                    (10., -2.),
                                    (0., 9.),
                                    (-5., 9.),
                                    (-10., 4.),
                                ]);
                                line(&[(-5., -1.), (3., 6.)]);
                            }
                            _ => line(&[
                                (-7., 1.),
                                (-7., -6.),
                                (-5., -6.),
                                (-4., -2.),
                                (-4., -9.),
                                (-2., -9.),
                                (-1., -3.),
                                (-1., -11.),
                                (1., -11.),
                                (2., -3.),
                                (2., -8.),
                                (4., -8.),
                                (5., -2.),
                                (6., -5.),
                                (8., -4.),
                                (7., 5.),
                                (4., 9.),
                                (-3., 9.),
                                (-10., 2.),
                                (-10., 0.),
                                (-7., 1.),
                            ]),
                        }
                        painter.text(
                            response.rect.right_bottom() - vec2(3., 1.),
                            Align2::RIGHT_BOTTOM,
                            key.name(),
                            FontId::proportional(11.),
                            WHITE,
                        );
                        if response.clicked() {
                            self.tool(key)
                        }
                    }
                });
            }
            Tab::Settings => {
                Frame::new()
                    .inner_margin(8)
                    .show(ui, |ui| self.settings(ui));
            }
            Tab::Layers => {
                Frame::new().inner_margin(6).show(ui, |ui| self.layers(ui));
            }
        }
    }
}
