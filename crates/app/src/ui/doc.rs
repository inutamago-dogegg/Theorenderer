use super::*;
mod beside;
mod controls;
pub(super) mod layers;
mod panes;
mod stages;
use egui_dock::{DockArea, DockState, NodeIndex, TabViewer};
use layers::{Icon, icon};
use std::collections::VecDeque;
use storage::{Mode, Receipt, Writer};
#[derive(Debug, Clone, Hash, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Tab {
    Tools,
    Canvas,
    Settings,
    Layers,
    Extra(String),
}
impl Tab {
    fn name(&self) -> &'static str {
        REG.panes
            .iter()
            .find(|p| p.tab == *self)
            .map_or("", |p| p.name)
    }
    pub(super) fn panes() -> impl Iterator<Item = Tab> {
        REG.panes
            .iter()
            .filter(|p| p.tab != Tab::Canvas)
            .map(|p| p.tab.clone())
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
                let label = if n.is_horizontal()
                    && dock[p.left_node()].is_parent()
                    && dock[p.right_node()].is_parent()
                {
                    "作品".into()
                } else {
                    pane_name(dock, side)
                };
                node.set_label(format!("{label}の{dimension}を変える"));
            }
        });
    }
}
const TOOL_CELL: f32 = 32.;
fn tool_count() -> usize {
    REG.tools.len() + 3
}
// 道具を一つも隠さずに並べられる、いちばん少ない列の数。
fn tool_columns(height: f32) -> usize {
    tool_count().div_ceil(((height + 4.) / 28.).max(1.) as usize)
}
// 時間を開くなどして低くなった間だけ、道具の欄を列の数に合わせて広げる。
fn widen_tools(dock: &mut DockState<Tab>) -> Option<(NodeIndex, f32, f32)> {
    let tree = dock.main_surface_mut();
    let (node, _) = tree.find_tab(&Tab::Tools)?;
    let area = tree[node].rect()?;
    let parent = node.parent()?;
    let egui_dock::Node::Horizontal(split) = &mut tree[parent] else {
        return None;
    };
    // 見出しと内側の余白を除く。
    let columns = tool_columns(area.height() - 34.);
    let need = columns as f32 * TOOL_CELL + 12.;
    let total = split.rect.width();
    let old = split.fraction;
    // 前の回に広げた幅でなく、本人の配置の幅と比べる。
    let width = total * if node.is_left() { old } else { 1. - old };
    if columns < 2 || !total.is_finite() || total <= need || width >= need {
        return None;
    }
    let part = need / total;
    split.fraction = if node.is_left() { part } else { 1. - part };
    Some((parent, old, split.fraction))
}
fn initial() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Canvas]);
    let tree = dock.main_surface_mut();
    let [work, side] = tree.split_right(NodeIndex::root(), 0.79, vec![Tab::Settings]);
    tree.split_left(work, 0.05, vec![Tab::Tools]);
    tree.split_below(side, 0.49, vec![Tab::Layers, references::tab()]);
    dock
}
pub(super) const SHAPE_STOPPED: &str = "形の足し引きを止めました";
/// 絵の表示倍率と位置。
type View = (f32, Vec2);
pub(super) struct Doc {
    stage_form: Option<stages::Form>,
    stage_start: usize,
    stage_motion: std::collections::BTreeMap<theo_core::Id, motion::State>,
    pub(super) outside: outside::Panel,
    pub path: PathBuf,
    pub state: registry::View,
    dormant: Vec<Tab>,
    brush_drag: Option<(f32, u8)>,
    brush_cancelled: bool,
    pub(super) export: export::PanelState,
    pub jobs: Vec<jobs::Job>,
    pub editor: Editor,
    pub color_group: Option<theo_core::EditGroup>,
    pub(super) dock: DockState<Tab>,
    pub solo: bool,
    pub dirty: bool,
    pub checkpoint: Project,
    pub continued: bool,
    pub failed: bool,
    pub save_failure: Option<(Mode, String)>,
    pub conflict: bool,
    pub status: String,
    pub refresh: bool,
    pub hand: bool,
    pub painting: bool,
    priority: Option<theo_core::priority::Drawing>,
    pub rect: Rect,
    #[cfg(test)]
    pub tools_rect: Rect,
    #[cfg(test)]
    pub layer_rows_rect: Rect,
    #[cfg(test)]
    pub height_record_clip: Rect,
    pub texture: Option<TextureId>,
    pub(super) fitting: fitting::Fitting,
    pub error: String,
    pub(super) writer: Writer,
    pub(super) past: compare::past::History,
    pending: VecDeque<(Mode, u64, Receipt, Option<Project>)>,
    pub(super) revision: u64,
    pub needs_write: bool,
    opened: theo_core::Workspace,
    layout_ready: bool,
    pub saved: bool,

    pub(super) pressure: Option<f32>,
    pen: Option<(TouchDeviceId, TouchId)>,
    panning: bool,
    pub(super) fit: bool,
    pub(super) thumbs: preview::LayerImages,
    hex: String,
    hue: f32,
    pub(super) color_open: bool,
    auto_height: f32,
    /// 前に絵を置いた広さと作品の大きさ、全体を収める前の倍率と位置。
    whole: Option<(Vec2, Vec2, Option<View>)>,
    beside: beside::Beside,
    last_scale: Option<f32>,
    other: (f32, u8),
    places: Vec<panes::Place>,
    pub(super) settings_hidden: bool,
    pending_panes: Option<Vec<Tab>>,
    pub saved_at: String,
    pub restored: bool,
    #[cfg(test)]
    pub(super) clock: Option<std::time::Instant>,
    stroke_saved: bool,
    stroke_write: Option<std::time::Instant>,
    restore_until: Option<std::time::Instant>,
    pub hidden: Option<u64>,
    pub attempted: Pos2,
    reset_requested: bool,
    drag_layer: Option<usize>,
    pub(super) follow_image: Rect,
    follow_drag: Option<(u64, [f64; 2], Pos2)>,
    pub(super) reveal: bool,
    shown_panes: Vec<Tab>,
    pane_change: Option<panes::Change>,
    pub(super) renaming: bool,
    focus_name: bool,
    pub(super) composing: bool,
    rename: String,
    rename_target: u64,
    pub(super) opacity: Option<u8>,
    cancelled: bool,
}
/// 絵の外から引き始めても横の欄をつかまないよう、全体を見せる時に周りへ空ける幅の合計。
/// 狭い窓では、絵の大きさを先に取る。
fn around(area: Vec2) -> f32 {
    (area.min_elem() * 0.1 - 16.).clamp(16., 48.)
}
impl Doc {
    pub fn new(path: PathBuf, p: Project, recovered: bool) -> Self {
        let writer = Writer::new(path.clone());
        Self::with_writer(path, p, recovered, writer)
    }
    pub fn with_writer(path: PathBuf, p: Project, recovered: bool, writer: Writer) -> Self {
        writer.set_past_offset(local_parts(SystemTime::now()).1);
        let layout = &p.workspace.layout;
        let hand = layout["hand"].as_bool().unwrap_or(false);
        let dock =
            serde_json::from_value::<DockState<Tab>>(layout.get("dock").unwrap_or(layout).clone())
                .ok()
                .filter(|d| d.main_surface().find_tab(&Tab::Canvas).is_some())
                .unwrap_or_else(initial);
        let mut doc = Self {
            stage_form: None,
            stage_start: 0,
            stage_motion: Default::default(),
            export: Default::default(),
            jobs: vec![],
            state: {
                let mut view = registry::View::for_project(&p);
                view.motion = motion::State::load(layout);
                view.scene.load_view(layout);
                view.compare.view.guides =
                    serde_json::from_value(layout["guides"].clone()).unwrap_or_default();
                view.drawing.surface.enabled = layout["onObject"].as_bool().unwrap_or(false);
                view.drawing.surface.object =
                    serde_json::from_value(layout["brushObject"].clone()).unwrap_or_default();
                view.drawing.load_captions(layout);
                view.references.load_drafts(layout);
                view.compare.ask.load_drafts(layout);
                view
            },
            dormant: serde_json::from_value(layout["dormant"].clone()).unwrap_or_default(),
            brush_drag: None,
            brush_cancelled: false,
            opened: p.workspace.clone(),
            layout_ready: false,
            saved_at: stamp(&path),
            restored: false,
            #[cfg(test)]
            clock: None,
            stroke_saved: false,
            stroke_write: None,
            restore_until: None,
            hidden: None,
            attempted: Pos2::ZERO,
            hue: 0.,
            color_open: false,
            whole: None,
            auto_height: layout["autoHeight"].as_f64().unwrap_or(0.49) as f32,
            beside: serde_json::from_value(layout["beside"].clone()).unwrap_or_default(),
            last_scale: None,
            places: serde_json::from_value(layout["places"].clone()).unwrap_or_default(),
            settings_hidden: false,
            pending_panes: None,
            other: serde_json::from_value(layout["other"].clone()).unwrap_or((12., 255)),
            writer,
            conflict: false,
            path,
            checkpoint: p.clone(),
            continued: recovered,
            failed: false,
            save_failure: None,
            outside: Default::default(),
            status: String::new(),
            editor: Editor::new(p),
            color_group: None,
            dock,
            solo: false,
            dirty: recovered,
            refresh: true,
            hand,
            painting: false,
            priority: None,
            rect: Rect::NOTHING,
            #[cfg(test)]
            tools_rect: Rect::NOTHING,
            #[cfg(test)]
            layer_rows_rect: Rect::NOTHING,
            #[cfg(test)]
            height_record_clip: Rect::NOTHING,
            texture: None,
            fitting: Default::default(),
            error: String::new(),
            pending: VecDeque::new(),
            past: Default::default(),
            revision: 0,
            needs_write: false,
            saved: false,

            pressure: None,
            pen: None,
            panning: false,
            fit: false,
            thumbs: Default::default(),
            hex: String::new(),
            reset_requested: false,
            drag_layer: None,
            follow_image: Rect::NOTHING,
            follow_drag: None,
            reveal: false,
            shown_panes: vec![],
            pane_change: None,
            renaming: false,
            focus_name: false,
            composing: false,
            rename: String::new(),
            rename_target: 0,
            opacity: None,
            cancelled: false,
        };
        // 使えない欄は表示せず、再登録時に同じ場所へ戻す。
        let mut dock = std::mem::replace(&mut doc.dock, DockState::new(vec![]));
        let missing: Vec<_> = dock
            .iter_all_tabs()
            .filter(|(_, t)| !REG.panes.iter().any(|p| p.tab == **t))
            .map(|(_, t)| t.clone())
            .collect();
        if !missing.is_empty() {
            doc.remember_panes(&dock);
        }
        for tab in missing {
            if let Some(path) = dock.find_tab(&tab) {
                dock.remove_tab(path);
                doc.dormant.push(tab)
            }
        }
        doc.dock = dock;
        for tab in std::mem::take(&mut doc.dormant) {
            if REG.panes.iter().any(|p| p.tab == tab) {
                doc.show_pane(tab)
            } else {
                doc.dormant.push(tab)
            }
        }
        doc.opened.layout = doc.layout();
        doc
    }
    pub fn reset(&mut self) {
        self.dock = initial();
        self.auto_height = 0.49;
        self.beside = Default::default();
        self.places.clear();
        self.solo = false;
    }
    pub fn fit(&mut self) {
        self.fit = true
    }
    pub fn changed(&mut self) {
        self.state.drawing.svg_notice = None;
        self.cancel_preview();
        self.restored = false;
        if self.hidden.take().is_some() {
            self.error.clear();
        }
        self.dirty = !self.editor.project().same_art(&self.checkpoint);
        self.continued = true;
        self.revision += 1;
        self.refresh = true;
        self.needs_write = true;
    }
    fn now(&self) -> std::time::Instant {
        #[cfg(test)]
        if let Some(now) = self.clock {
            return now;
        }
        std::time::Instant::now()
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
        self.did_restore();
    }
    pub(super) fn did_restore(&mut self) {
        self.state.selection.clear();
        self.state.groups.clear();
        self.changed();
        self.restored = true;
        self.restore_until = Some(self.now() + Duration::from_secs(5));
    }
    pub fn move_selected(&mut self, up: bool) {
        let i = self.selected_index();
        let p = self.editor.project();
        let same = |&n: &usize| p.layers()[n].stage == p.selected_stage();
        let Some(next) = (if up {
            (i + 1..p.layers().len()).find(same)
        } else {
            (0..i).rev().find(same)
        }) else {
            return;
        };
        if next != i && next < self.editor.project().layers().len() {
            self.edit(Edit::Move(next));
            self.reveal = true;
        }
    }
    /// 前の形へ戻している間の「元に戻す」は、戻すのをやめる。
    pub fn can_undo(&self) -> bool {
        self.past.waiting() || self.editor.can_undo() || calculations::can_restore(self)
    }
    pub fn history(&mut self, undo: bool) {
        let before = self.editor.project().selected_stage();
        let old_size = self.editor.project().size();
        let old_duration = self.editor.project().stage_duration(before);
        if undo && self.past.cancel() {
            return;
        }
        if self.editor.selection_history(undo) {
            if undo {
                self.editor.undo();
            } else {
                self.editor.redo();
            }
            self.refresh_area();
            return;
        }
        if undo && calculations::restore(self) {
            return;
        }
        if undo && self.editor.can_undo() {
            let area = self.moved_from();
            self.editor.undo();
            if let Some(area) = area {
                self.return_area(area);
            }
        } else if !undo && self.editor.can_redo() {
            self.editor.redo()
        } else {
            return;
        }
        if before != self.editor.project().selected_stage() {
            self.stage_changed(before);
        } else if old_size != self.editor.project().size()
            || old_duration != self.editor.project().stage_duration(before)
        {
            self.export.stage_changed();
        }
        self.stage_form = None;
        let p = self.editor.project();
        self.state.references.after_history(p);
        self.state
            .selection
            .retain(|id| p.item(*id).is_ok() || p.layer(*id).is_ok());
        self.state.groups.retain(|id| p.item(*id).is_ok());
        self.changed()
    }
    pub fn edit(&mut self, edit: Edit) {
        if self.renaming && !self.composing {
            self.commit_name();
        }
        if self.edit_reel(&edit) || self.edit_cut(&edit) {
            return;
        }
        let previous = self.editor.project().workspace.selected;
        match self.whole(|d| d.editor.edit(edit)) {
            Ok(()) => {
                if previous != self.editor.project().workspace.selected {
                    self.state.selection.clear();
                    self.state.groups.clear();
                }
                self.changed()
            }
            Err(e) => self.error = e.into(),
        }
    }
    pub(in crate::ui) fn finish_input(&mut self) {
        self.finish_stroke();
        self.commit_opacity();
        self.commit_name();
        self.editor.workspace().layout = self.layout();
    }
    pub(super) fn finish_stroke(&mut self) {
        self.finish_face();
        self.finish_vector();
        if self.painting {
            self.painting = false;
            self.priority = None;
            if self.editor.finish(false) > 0 {
                self.changed()
            }
        }
    }
    // 描きかけの画素を既存の書き手に渡す。筆の履歴と入力は切らない。
    pub(super) fn recover_stroke(&mut self, ctx: &Context) {
        let now = self.now();
        let interval = Duration::from_secs(2);
        let elapsed = now.duration_since(*self.stroke_write.get_or_insert(now));
        if elapsed < interval {
            ctx.request_repaint_after(interval - elapsed);
        } else if !self.waiting() && !self.failed {
            self.stroke_write = Some(now);
            self.stroke_saved = true;
            self.editor.workspace().layout = self.layout();
            self.queue(Mode::Recovery, None);
            ctx.request_repaint_after(interval);
        }
    }
    fn layout(&self) -> serde_json::Value {
        let mut layout = serde_json::json!({"dock":self.dock,"hand":self.hand,"places":self.places,"other":self.other});
        layout["guides"] = serde_json::json!(self.state.compare.view.guides);
        layout["brushObject"] = serde_json::json!(self.state.drawing.surface.object);
        layout["onObject"] = self.state.drawing.surface.enabled.into();
        layout["autoHeight"] = self.auto_height.into();
        if self.beside.used() {
            layout["beside"] = serde_json::to_value(&self.beside).unwrap_or_default();
        }
        motion::save(self, &mut layout);
        self.state.drawing.save_captions(&mut layout);
        self.state.references.save_drafts(&mut layout);
        self.state.compare.ask.save_drafts(&mut layout);
        if !self.dormant.is_empty() {
            layout["dormant"] = serde_json::json!(self.dormant);
        }
        self.state.scene.save_view(&mut layout);
        layout["selection"] = serde_json::json!(self.state.selection);
        layout["scene"] = (self.screen_id() == "scene"
            || (matches!(self.screen_id(), "compare" | "references" | "past")
                && self.state.return_scene))
            .into();
        layout
    }
    pub fn write(&mut self, mode: Mode) {
        if mode == Mode::Save {
            #[cfg(feature = "replay")]
            replay::reject_ime_action("保存");
            self.finish_stroke();
            self.finish_letters();
        }
        if mode == Mode::Recovery
            && (self.renaming
                || self.state.drawing.drag.is_some()
                || self.state.drawing.surface.drawing())
        {
            // 直前の編集の自動保存で、入力中の名前や線を途中で確定しない。
            self.editor.workspace().layout = self.layout();
        } else {
            self.finish_input();
        }
        self.queue(mode, None)
    }
    pub fn flush(&mut self, copy: Option<PathBuf>) {
        self.finish_field_change();
        self.finish_stroke();
        self.finish_letters();
        self.finish_input();
        if self.revision == 0
            && !self.failed
            && !self.needs_write
            && !self.waiting()
            && copy.is_none()
            && self.opened == self.editor.project().workspace
        {
            return;
        }
        let mode = if self.needs_write
            || (self.continued && self.revision != 0)
            || self.waiting()
            || copy.is_some()
        {
            Mode::Recovery
        } else {
            Mode::WorkspaceOnly
        };
        self.queue(mode, copy);
    }
    fn queue(&mut self, mode: Mode, copy: Option<PathBuf>) {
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
        if mode != Mode::Recovery && !self.error.contains(SHAPE_STOPPED) {
            self.error.clear();
        }
    }
    pub fn waiting(&self) -> bool {
        !self.pending.is_empty() || self.past.waiting()
    }
    // 保存の返事の後も、前の形を残し終わるまでは作品を閉じない。
    pub(super) fn keeping(&self) -> bool {
        self.past.keeping() || self.writer.past().keeping()
    }
    pub(super) fn can_restore_past(&self) -> bool {
        self.pending.is_empty() && self.hands_free()
    }
    /// 筆やドラッグの途中ではない。
    pub(super) fn hands_free(&self) -> bool {
        !self.painting
            && self.state.drawing.drag.is_none()
            && self.drag_layer.is_none()
            && self.brush_drag.is_none()
            && self.state.owner.is_none()
            && !self.state.compare.dragging()
            && !self.previewing()
    }
    #[cfg(test)]
    pub(super) fn wait_for_reference_save(&mut self, receipt: Receipt) {
        self.pending.push_back((
            Mode::Save,
            self.revision,
            receipt,
            Some(self.editor.project().clone()),
        ));
    }
    pub fn poll(&mut self, ctx: &Context) {
        if let Some(end) = self.restore_until {
            let delay = end.saturating_duration_since(self.now());
            if delay.is_zero() {
                self.restored = false;
                self.restore_until = None;
            } else {
                ctx.request_repaint_after(delay);
            }
        }
        self.saved = false;
        while let Some((mode, rev, rx, checkpoint)) = self.pending.front() {
            let result = match rx.try_recv() {
                Ok(r) => r,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => Err(std::io::Error::other("保存が中断されました")),
            };
            self.conflict = result
                .as_ref()
                .is_err_and(|e| e.to_string() == storage::CONFLICT);
            self.failed = self.conflict
                || result.is_err()
                    && (*mode != Mode::WorkspaceOnly
                        || [
                            "captionDrafts",
                            "askWords",
                            "askPaste",
                            "referenceDrafts",
                            "motionNames",
                        ]
                        .iter()
                        .any(|&key| {
                            self.editor.project().workspace.layout.get(key).is_some()
                                || self.opened.layout.get(key).is_some()
                        }));
            match result {
                Ok(()) => {
                    if *mode != Mode::Recovery
                        || self.error.starts_with("続きを自動保存できません")
                        || self.error == storage::clips::PENDING_MESSAGE
                    {
                        // 保存が済んでも、形を直すまでは理由を残す。
                        if !self.error.contains(SHAPE_STOPPED) {
                            self.error.clear();
                        }
                        self.save_failure = None;
                    }
                    if let Some(p) = checkpoint {
                        self.checkpoint = p.clone();
                        self.checkpoint.name.clone_from(&self.editor.project().name);
                        self.saved = true;
                        self.dirty = !self.editor.project().same_art(p);
                        self.continued = *rev != self.revision;
                    }
                    if matches!(mode, Mode::Save | Mode::Create) {
                        self.saved_at = stamp(&self.path);
                    }
                    self.status.clear();
                }
                Err(e) => {
                    let title = &self.editor.project().name;
                    let what =
                        if *mode == Mode::Create && e.kind() == std::io::ErrorKind::AlreadyExists {
                            "同じ名前のフォルダがあります。作品名を変えてください"
                        } else if *mode == Mode::Recovery {
                            "続きを自動保存できません"
                        } else if *mode == Mode::Create {
                            &format!("「{title}」を作成できません")
                        } else if *mode == Mode::WorkspaceOnly {
                            "次回の画面配置を保存できません"
                        } else {
                            &format!("「{title}」を保存できません")
                        };
                    self.error = if storage::clips::busy(&e) {
                        e.to_string()
                    } else if *mode == Mode::Recovery && self.error.contains("を保存できません")
                    {
                        format!(
                            "「{title}」を保存できません。自動保存も失敗しています。{}",
                            reason(&e)
                        )
                    } else {
                        format!(
                            "{what}。{}",
                            if e.kind() == std::io::ErrorKind::PermissionDenied {
                                "別の保存先を選んでください。".to_string()
                            } else {
                                reason(&e)
                            }
                        )
                    };
                    let retry = if *mode == Mode::Recovery
                        && self
                            .save_failure
                            .as_ref()
                            .is_some_and(|(m, _)| *m == Mode::Save)
                    {
                        Mode::Save
                    } else {
                        *mode
                    };
                    self.save_failure = Some((retry, self.error.clone()));
                    if *mode == Mode::Save && self.continued && !self.conflict {
                        self.needs_write = true
                    }
                }
            }
            self.pending.pop_front();
        }
        self.poll_past(ctx);
        if self.error.is_empty()
            && let Some(msg) = self.writer.take_past_notice()
        {
            self.error = msg;
        }
        if self.waiting() || self.keeping() {
            ctx.request_repaint_after(Duration::from_millis(20))
        }
    }
    pub fn add_layer(&mut self) {
        let p = self.editor.project();
        let name = (1u64..)
            .map(|n| format!("レイヤー{n}"))
            .find(|name| !p.layers().iter().any(|l| l.name == *name))
            .unwrap();
        self.edit(Edit::Add(name));
        self.reveal = true;
    }
    pub fn toggle(&mut self, id: u64) {
        if motion::toggle_visibility(self, id) {
            return;
        }
        match self.editor.toggle_visibility(id) {
            Ok(()) => {
                if self.hidden.is_some() {
                    self.error.clear();
                }
                self.changed()
            }
            Err(e) => self.error = e.into(),
        }
    }
    pub fn restore_label(&self) -> String {
        "作品を保存時の状態に戻す".to_string()
    }
    pub fn saving(&self) -> bool {
        self.pending.iter().any(|p| p.0 == Mode::Save)
    }
    /// 端まで届く線や形は、絵の外から引き始められる。
    fn starts_at(&self, image: Rect, pos: Pos2) -> bool {
        image.contains(pos)
            || self.screen_id() == "canvas"
                && !self.state.compare.view.mode().active()
                && matches!(
                    self.state.drawing.mode,
                    "" | "長方形" | "楕円" | "多角形" | "直線" | "曲線" | "選択"
                )
    }
    pub fn tool(&mut self, key: Key) {
        self.finish_field_change();
        self.state.scene.layer_mode = None;
        self.cancel_region();
        self.finish_stroke();
        self.state.drawing.gradient_drag = None;
        self.state.drawing.mode = "";
        self.state.tool = None;
        self.hand = key == Key::H;
        if !self.hand {
            let b = &mut self.editor.workspace().brush;
            if b.erase != (key == Key::E) {
                std::mem::swap(&mut b.diameter, &mut self.other.0);
                std::mem::swap(&mut b.opacity, &mut self.other.1);
                b.erase = !b.erase;
            }
        }
    }
    pub fn cancel(&mut self) {
        if self.fitting.cancel() {
            self.refresh = true;
            return;
        }
        self.state.sparks.drag = None;
        self.state.scene.layer_drag = None;
        if self.screen_id() == "references" {
            references::escape(self);
            return;
        }
        if matches!(self.state.drawing.mode, "surface" | "pin" | "reattach") {
            self.state.drawing.mode = "";
        }
        if self.screen_id() == "scene" && self.state.nodes.faces.is_some() {
            nodes::end_faces(self);
            self.cancel_preview();
            return;
        }
        if self.screen_id() == "scene" {
            scene::escape(self);
        }
        self.cancel_region();
        self.state.drawing.surface.cancel();
        self.state.drawing.gradient_drag = None;
        self.state.drawing.drag_stop = None;
        self.state.drawing.drag = None;
        self.state.drawing.moving = None;
        self.cancel_preview();
        self.cancel_mark();
        if let Some((size, alpha)) = self.brush_drag.take() {
            let b = &mut self.editor.workspace().brush;
            b.diameter = size;
            b.opacity = alpha;
            self.brush_cancelled = true;
        }
        self.drag_layer = None;
        self.follow_drag = None;
        if self.state.drawing.mode == "follow" {
            self.state.drawing.mode = "選択";
        }
        self.renaming = false;
        self.cancelled = true;
        self.opacity = None;
        self.rename.clear();
        self.editor.finish(true);
        if self.painting && self.stroke_saved {
            self.needs_write = true;
        }
        self.painting = false;
        self.priority = None;
        self.refresh = true;
    }
    pub fn body(&mut self, ui: &mut Ui) {
        self.state.references.side_rect = None;
        references::poll(self, ui);
        if matches!(self.screen_id(), "compare" | "past") {
            self.screen(ui);
            return;
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.brush_drag = None;
            self.brush_cancelled = false;
        }
        if self.state.owner.is_some() && !ui.input(|i| i.focused) {
            self.finish_field_change()
        }

        if self.screen_id() == "references" {
            self.receive(ui, &Tab::Canvas);
            self.screen(ui);
            return;
        }
        if self.state.compare.view.mode().active() && !self.state.compare.view.panels {
            self.screen(ui);
            return;
        }
        if self.solo {
            self.receive(ui, &Tab::Canvas);
            self.screen(ui);
            let pos = ui.max_rect().right_top() - vec2(96., -6.);
            ui.scope_builder(
                UiBuilder::new().max_rect(Rect::from_min_size(pos, vec2(92., 24.))),
                |ui| {
                    Frame::new().fill(DARK).inner_margin(3).show(ui, |ui| {
                        ui.colored_label(WHITE, {
                            let key = bindings::label(ui.ctx(), "solo");
                            if key.is_empty() {
                                "作品だけを表示".into()
                            } else {
                                format!("{key}で戻す")
                            }
                        })
                    });
                },
            );
            return;
        }
        let mut dock = std::mem::replace(&mut self.dock, DockState::new(vec![]));
        let mut style = egui_dock::Style::from_egui(ui.style().as_ref());
        let scale = ui.pixels_per_point();
        if let Some(old) = self.last_scale.replace(scale)
            && old != scale
            && let Some((n, _)) = dock.main_surface().find_tab(&Tab::Tools)
            && dock.main_surface()[n].tabs_count() == 1
            && let Some(parent) = n.parent()
            && let egui_dock::Node::Horizontal(split) = &mut dock.main_surface_mut()[parent]
        {
            let fraction = if n.is_left() {
                split.fraction
            } else {
                1. - split.fraction
            };
            let width = (fraction * scale / old).clamp(0.01, 0.99);
            split.fraction = if n.is_left() { width } else { 1. - width };
        }
        // 自動で置いた位置から境目が動いていれば、保存後も本人の配置を守る。
        // 曲を選んで資料を開いた時は、再生、「残す」、残した言葉までを一度に見せる。
        let song = self.state.references.song_beside(self.editor.project());
        let tree = dock.main_surface_mut();
        let list = if song
            && let Some((node, tab)) = tree.find_tab(&references::tab())
            && matches!(&tree[node], egui_dock::Node::Leaf(l) if l.active == tab)
            && tree
                .find_tab(&Tab::Layers)
                .is_some_and(|(layers, _)| layers == node)
        {
            references::tab()
        } else {
            Tab::Layers
        };
        if let Some((top, a)) = tree.find_tab(&Tab::Settings)
            && let Some((bottom, b)) = tree.find_tab(&list)
            && let Some(parent) = top.parent()
            && parent.left() == top
            && parent.right() == bottom
            && matches!(&tree[top], egui_dock::Node::Leaf(l) if l.active == a)
            && matches!(&tree[bottom], egui_dock::Node::Leaf(l) if l.active == b)
            && let egui_dock::Node::Vertical(split) = &mut tree[parent]
            && (split.fraction - self.auto_height).abs() < f32::EPSILON
        {
            self.auto_height = if list != Tab::Layers {
                let height = split.rect.height().max(1.);
                (1. - 380. / height).clamp(0.2, 0.49)
            } else if self.screen_id() == "scene" && !scene::selected(self).is_empty() {
                // 不透明度と下端の操作列の間に六行を残す。
                let line = ui
                    .text_style_height(&TextStyle::Body)
                    .max(ui.text_style_height(&TextStyle::Button))
                    .ceil();
                let layers = 6. * 28. + 2. * (line + 2.).max(22.) + 56.;
                // 時間を開いたときも位置、向き、大きさと、次の見出しまで見る。
                let height = split.rect.height().max(1.);
                let settings = if self.state.motion.open { 262. } else { 0. };
                ((height - layers).max(settings) / height).clamp(0.25, 0.68)
            } else if self.screen_id() == "canvas" && self.state.motion.open {
                // 時間を開くと右の列が低くなる。動かす項目を先に見せ、レイヤーは四行残す。
                let height = split.rect.height().max(1.);
                (1. - 212. / height).clamp(0.49, 0.62)
            } else {
                0.49
            };
            split.fraction = self.auto_height;
        }
        self.remember_panes(&dock);
        let split = self.prepare_beside(&mut dock, ui);
        let tools = widen_tools(&mut dock);
        style.separator.extra = 68.;
        style.separator.extra_interact_width = 8.;
        style.separator.width = 6.;
        style.separator.color_idle = Color32::from_rgb(147, 144, 136);
        style.tab_bar.show_scroll_bar_on_overflow = false;
        style.tab_bar.bg_fill = PANEL;
        style.tab_bar.inner_margin = Margin::symmetric(TAB_PAD as i8, 0);
        style.buttons.show_tab_bar_size = 0.;
        style.buttons.show_tab_bar_hover_expand = 0.;
        style.tab_bar.corner_radius = CornerRadius::ZERO;
        style.tab.tab_body.bg_fill = PANEL;
        style.tab.tab_body.corner_radius = CornerRadius::ZERO;
        style.tab.tab_body.stroke = Stroke::NONE;
        style.tab.tab_body.inner_margin = Margin::ZERO;
        style.tab_bar.hline_color = Color32::from_rgb(147, 144, 136);
        style.tab.hline_below_active_tab_name = true;
        style.main_surface_border_rounding = CornerRadius::ZERO;
        let initial_fit = self.fit && !self.layout_ready;
        self.settings_hidden = !dock.iter_leaves().any(|(_, leaf)| {
            !leaf.collapsed && leaf.tabs.get(leaf.active.0) == Some(&Tab::Settings)
        });
        self.shown_panes = dock.iter_all_tabs().map(|(_, t)| t.clone()).collect();
        self.pending_panes = Some(Vec::new());
        if let Some((canvas, _)) = dock.main_surface().find_tab(&Tab::Canvas) {
            let node = &mut dock.main_surface_mut()[canvas];
            node.set_tab_bar_hidden(node.tabs_count() == 1);
        }
        DockArea::new(&mut dock)
            .hidable_tab_bars(true)
            .style(style)
            .tab_context_menus(false)
            .show_leaf_close_all_buttons(false)
            .show_leaf_collapse_buttons(false)
            .show_inside(ui, self);
        name_splitters(ui, &dock);
        if let Some((node, old, wide)) = tools
            && let egui_dock::Node::Horizontal(split) = &mut dock.main_surface_mut()[node]
            && split.fraction == wide
        {
            split.fraction = old;
        }
        self.finish_beside(&mut dock, ui, split);
        self.dock = dock;
        for tab in self.pending_panes.take().unwrap_or_default() {
            self.show_pane(tab);
            ui.ctx().request_repaint();
        }
        if self.pane_change.is_some() {
            self.change_panes();
            ui.ctx().request_repaint();
        }
        nodes::open_pending(self);
        calculations::finish(self, ui);
        // 最初の配置で決まる幅や高さを、本人による変更と数えない。
        if self.revision == 0 && self.last_scale.is_some() && !self.layout_ready {
            self.opened.layout = self.layout();
            self.layout_ready = true;
            // 道具欄の最小幅が初回の描画で決まる。開いた作品の保存済み倍率は変えない。
            if initial_fit {
                self.fit = true;
                ui.ctx().request_repaint();
            }
        }
        if self.reset_requested {
            self.reset_requested = false;
            self.reset();
        }
    }
    /// 絵の全体が見えていた時は、欄を開いて狭くなっても全体を収め、閉じたら元の倍率に戻す。
    pub(super) fn keep_whole(&mut self, area: Vec2, size: Vec2) {
        let ws = self.editor.workspace();
        let (zoom, pan) = (ws.zoom, Vec2::from(ws.pan));
        let fit = |area: Vec2| {
            ((area.x - around(area)) / size.x)
                .min((area.y - around(area)) / size.y)
                .clamp(0.01, 64.)
        };
        let shown = |area: Vec2, zoom: f32, pan: Vec2| {
            let edge = size * zoom * 0.5 + pan.abs();
            edge.x <= area.x * 0.5 + 0.5 && edge.y <= area.y * 0.5 + 0.5
        };
        let mut before = None;
        if let Some((old, last, saved)) = self.whole
            && last == size
        {
            let fitted = (zoom / fit(old) - 1.).abs() < 1e-3 && pan.length() < 1.;
            before = saved.filter(|_| fitted);
            if old != area && !self.fit && self.layout_ready {
                if fitted {
                    if let Some((zoom, pan)) = before.filter(|&(zoom, pan)| shown(area, zoom, pan))
                    {
                        let ws = self.editor.workspace();
                        (ws.zoom, ws.pan) = (zoom, pan.into());
                        before = None;
                    } else {
                        self.fit = true;
                    }
                } else if shown(old, zoom, pan) && !shown(area, zoom, pan) {
                    before = Some((zoom, pan));
                    self.fit = true;
                }
            }
        }
        self.whole = Some((area, size, before));
    }
    pub fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            if self.screen_id() == "canvas" && ui.available_width() < 1000. {
                // 道具を替えても左側のボタンは動かさず、右端の数値欄まで残す。
                ui.spacing_mut().button_padding.x = 3.;
                ui.spacing_mut().item_spacing.x = 3.;
            }
            ui.add_space(10.);
            for (undo, kind, label, enabled) in [
                (
                    true,
                    Icon::Undo,
                    bindings::hint(ui.ctx(), "元に戻す ", "undo"),
                    self.can_undo(),
                ),
                (
                    false,
                    Icon::Redo,
                    bindings::hint(ui.ctx(), "やり直す ", "redo")
                        .split(" / ")
                        .next()
                        .unwrap()
                        .to_owned(),
                    self.editor.can_redo(),
                ),
            ] {
                if icon(ui, kind, &label, enabled).clicked() && enabled {
                    self.history(undo);
                }
            }
            ui.separator();
            if matches!(self.screen_id(), "compare" | "past") {
                let size = self.editor.project().size();
                self.state
                    .compare
                    .view
                    .menu(ui, self.state.motion.open, size);
            }
            if self.screen_id() == "past" {
                if ui
                    .button("全体を表示")
                    .on_hover_text(bindings::label(ui.ctx(), "fit"))
                    .clicked()
                {
                    self.past.fit();
                }
                return;
            }

            if self.screen_id() == "compare" {
                self.state.compare.toolbar(ui);
                return;
            }
            if self.screen_id() == "scene" {
                scene::toolbar(self, ui);
                return;
            }
            if self.state.compare.view.mode().active()
                && !self.state.motion.open
                && ui
                    .button(if self.state.playing {
                        "停止"
                    } else {
                        "再生"
                    })
                    .clicked()
            {
                motion::play(self);
            }
            if !self.state.compare.view.mode().active() || self.state.compare.view.panels {
                self.controls(ui);
            }
        });
    }
    fn canvas(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        response.context_menu(|ui| scene::effect_menu(self, ui));
        self.rect = rect;
        let temporary = self.fitting.size();
        let (w, h) = temporary.unwrap_or_else(|| self.editor.project().size());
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
        let inside = response.hovered() && !self.beside.covers(pointer);
        if inside && (pressed || middle) {
            self.state.compare.view.lock_stroke(true);
        }
        let pos = pointer.unwrap_or(rect.center());
        self.state.compare.view.pointer(ui, inside);
        let mode = self.state.compare.view.mode();
        if !mode.active() && !self.state.compare.ask.open && temporary.is_none() {
            self.keep_whole(rect.size(), size);
        }
        let ws = self.editor.workspace();
        let (mut magnification, mut pan) = self
            .state
            .compare
            .view
            .camera
            .filter(|_| mode.active())
            .unwrap_or((ws.zoom, Vec2::from(ws.pan)));
        // 依頼欄を閉じたら、元の拡大率と位置に戻る。
        let asking = self.state.compare.ask.open && !mode.active();
        if asking
            && let Some((area, zoom, offset)) = self.state.compare.ask.camera
            && area == rect.size()
        {
            magnification = zoom;
            pan = offset;
        }
        if self.fit || self.fitting.trial() {
            magnification = ((rect.width() - around(rect.size())) / size.x)
                .min((rect.height() - around(rect.size())) / size.y)
                .clamp(0.01, 64.);
            pan = Vec2::ZERO;
            self.fit = false
        }
        magnification = magnification.clamp(0.01, 64.);

        if !mode.small() && inside && wheel != 0. {
            let next = (magnification * (wheel * 0.003).exp()).clamp(0.01, 64.);
            let anchor = pos - rect.center();
            pan = anchor - (anchor - pan) * (next / magnification);
            magnification = next;
        }
        if !mode.small()
            && self.state.owner.is_none()
            && inside
            && (middle || pressed && (space || self.hand))
        {
            self.panning = true
        }
        if !down && !middle {
            self.panning = false
        }
        if self.panning {
            pan += delta
        }
        let limit = ((rect.size() + size * magnification) * 0.5 - vec2(12., 12.)).max(Vec2::ZERO);
        pan = pan.clamp(-limit, limit);
        if temporary.is_some() {
            // 試す間の倍率と位置は作品に残さない。
        } else if mode.active() {
            self.state.compare.view.camera = Some((magnification, pan));
        } else if asking {
            self.state.compare.ask.camera = Some((rect.size(), magnification, pan));
        } else {
            ws.zoom = magnification;
            ws.pan = pan.into();
        }

        let extent = size * magnification;
        let origin = rect.center() + pan - extent * 0.5;
        let image = Rect::from_min_size((origin * scale).round() / scale, extent);
        let image = if mode.small() {
            mode.thumbnail(rect, size)
        } else {
            image
        };
        let zoom = image.width() / w as f32;
        let radius = ws.brush.diameter * zoom * 0.5;
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0, SURROUND);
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
        if (temporary.is_some()
            || mode.active()
            || !self.drawing_detail(&painter, image, self.revision))
            && let Some(id) = self.view_texture(ui)
        {
            painter.image(id, image, mode.uv(), Color32::WHITE);
        }
        self.state.compare.view.guides.paint(
            &painter.with_clip_rect(image.intersect(rect)),
            image,
            (w, h),
            mode.uv().min.x > 0.,
        );
        if asking
            && (self.state.compare.ask.whole
                || (self.editor.selection.is_none()
                    && !self.editing_line()
                    && self
                        .selection()
                        .iter()
                        .all(|id| id.0 == theo_core::Kind::Layer)))
        {
            compare::ask_frame(&painter, image.intersect(rect));
        }
        self.follow_image = image;
        if self.screen_id() == "canvas"
            && self.state.compare.ask.draw_contours(
                self.editor.project(),
                &painter,
                image,
                inside.then_some(pos),
                pressed && !self.panning && !space,
                mode.uv().min.x > 0.,
            )
        {
            return;
        }
        if !mode.active()
            && !asking
            && !self.panning
            && !space
            && !middle
            && scene::pivot::canvas(self, ui, &response, image)
        {
            return;
        }
        let source = mode.point(image, pos);
        if !mode.active() && !self.hand && !asking && self.screen_id() == "canvas" && {
            let press = pressed && inside && !self.panning;
            self.picture_frame(ui, &painter, image, pos, press, down)
                || self.shape_frame(ui, &painter, image, pos, press, down)
        } {
            return;
        }
        if !mode.active() && !self.hand && !self.panning && !asking {
            if pressed
                && inside
                && image.contains(pos)
                && !self.editing_letters()
                && self.state.drawing.mode == "選択"
                && self.screen_id() == "canvas"
                && !ui.input(|i| i.modifiers.alt || i.modifiers.shift)
            {
                if !ui.input(|i| i.modifiers.command) {
                    self.pick_layer(self.follow_xy(image, pos), zoom);
                }
                let p = self.editor.project();
                let l = &p.layers()[self.selected_index()];
                let xy = self.follow_xy(image, pos);
                if !l.fixed
                    && p.items(theo_core::Kind::Object)
                        .any(|i| i.stage == Some(l.stage))
                    && render::scene::surface::follow::hit(p, l, xy)
                {
                    self.follow_drag = Some((l.id, xy, pos));
                }
            }
            if let Some((id, grab, start)) = self.follow_drag {
                if down {
                    painter.line_segment(
                        [start, pos],
                        Stroke::new(1.5, ui.visuals().selection.stroke.color),
                    );
                    painter.circle_stroke(pos, 5., ui.visuals().selection.stroke);
                } else {
                    self.follow_drag = None;
                    if ui.input(|i| i.pointer.primary_released())
                        && image.contains(pos)
                        && rect.contains(pos)
                        && start.distance(pos) > 3.
                        && let Err(e) = self.follow_at(id, self.follow_xy(image, pos), Some(grab))
                    {
                        self.error = e;
                    }
                }
                return;
            }
        }
        if !self.hand && self.state.drawing.mode == "fill" {
            if !asking && inside && pressed && !self.panning {
                self.fill_input((source - image.min) / zoom);
            }
            return;
        }
        if !self.hand && self.state.drawing.mode == "gradient" {
            if asking {
                return;
            }
            self.gradient_input(
                ui,
                &painter,
                image,
                pos,
                inside && pressed && !self.panning && image.contains(pos),
                down,
            );
            return;
        }
        if self.spark_selected()
            && self.state.drawing.mode == "選択"
            && !mode.active()
            && !self.hand
            && !asking
            && self.spark_canvas(
                &painter,
                image,
                pos,
                inside && pressed && !self.panning,
                down,
            )
        {
            return;
        }
        if !mode.active()
            && !asking
            && self.screen_id() == "canvas"
            && self.fit_handles(
                ui,
                &painter,
                image,
                inside && pressed && !space && !self.hand,
                down,
                pos,
            )
        {
            return;
        }
        // 再生中は絵だけを見せ、触った時に枠を出す。
        if !self.hand
            && !(self.state.playing
                && !pressed
                && !down
                && !self.editing_letters()
                && !self.moving_letters())
            && self.letter_input(
                ui,
                image,
                source,
                inside && pressed && !self.panning && image.contains(pos),
                down,
            )
        {
            return;
        }
        if self.marks(
            &REG.marks,
            &painter,
            image,
            inside && pressed && !self.panning,
            down,
            source,
        ) || self.state.tool.is_some()
        {
            return;
        }
        if inside
            && (ui.input(|i| i.modifiers.alt) || self.state.drawing.mode == "sample_color")
            && !self.painting
            && self.state.drawing.drag.is_none()
        {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            let tip = pos + vec2(5., -5.);
            painter.line_segment([tip, tip + vec2(9., -9.)], Stroke::new(5., Color32::BLACK));
            painter.line_segment([tip, tip + vec2(9., -9.)], Stroke::new(2., Color32::WHITE));
            if pressed && image.contains(pos) {
                let xy = (source - image.min) / zoom;
                self.sample_art(xy.x as u32, xy.y as u32);
                self.hex.clear();
            }
            return;
        }
        if self.screen_id() == "scene" && mode.active() {
            return;
        }
        if !self.hand
            && !mode.active()
            && self.face_input(
                &painter,
                image,
                pos,
                inside && !self.panning,
                inside && pressed && !self.panning && image.contains(pos),
                down,
            )
        {
            return;
        }
        let p = self.editor.project();
        let map = render::scene::surface::follow::projection(p, &p.layers()[self.selected_index()]);
        if !self.hand
            && self.draw_input(
                &painter,
                image,
                pos,
                inside && pressed && !self.panning && self.starts_at(image, pos),
                down,
                (self.pressure, map.as_ref()),
            )
        {
            if !down {
                self.pressure = None;
            }
            return;
        }
        if !mode.active()
            && inside
            && !self.hand
            && !self.panning
            && !self.dot_cursor(&painter, image, pos)
        {
            painter.circle_stroke(pos, radius, Stroke::new(3., Color32::BLACK));
            painter.circle_stroke(pos, radius, Stroke::new(1., Color32::WHITE));
        }
        let Some(map) = map else {
            return;
        };
        let canvas_xy =
            |at: Pos2| <[f32; 2]>::from((mode.point(image, at) - image.min) / zoom).map(f64::from);
        let point = |doc: &Self, at| {
            let p = doc.editor.project();
            motion::layer_point(
                p,
                &p.layers()[doc.selected_index()],
                Vec2::from(map.local(canvas_xy(at)).map(|v| v as f32)),
            )
        };
        #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
        let _pen = super::replay::brush::timer(0);
        #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
        let was_painting = self.painting;
        let mut first = pos;
        let mut moves = Vec::new();
        let mut initial_pressure = self.pressure;
        if !self.painting {
            self.pen = None;
        }
        if pressed || self.painting {
            ui.input(|i| {
                // ペンは同時に届くポインター移動と重ねず、各点の筆圧を使う。
                for event in &i.events {
                    if let Event::Touch {
                        device_id,
                        id,
                        phase,
                        pos,
                        force: Some(force),
                    } = event
                    {
                        let key = (*device_id, *id);
                        match phase {
                            TouchPhase::Start if pressed && self.pen.is_none() => {
                                self.pen = Some(key);
                                first = *pos;
                                initial_pressure = Some(*force);
                            }
                            TouchPhase::Move if self.pen == Some(key) => {
                                moves.push((*pos, Some(*force)));
                            }
                            _ => {}
                        }
                    }
                }
                if self.pen.is_some() {
                    return;
                }
                let mut active = self.painting;
                for event in &i.events {
                    match event {
                        Event::PointerButton {
                            button: PointerButton::Primary,
                            pos: at,
                            pressed: true,
                            ..
                        } => {
                            first = *at;
                            active = true;
                        }
                        Event::PointerButton {
                            button: PointerButton::Primary,
                            pos: at,
                            pressed: false,
                            ..
                        } if active => {
                            moves.push((*at, self.pressure));
                            break;
                        }
                        Event::PointerMoved(at) if active => moves.push((*at, self.pressure)),
                        _ => {}
                    }
                }
            });
        }
        if inside
            && pressed
            && !self.panning
            && self.starts_at(image, first)
            && map.visible(canvas_xy(first))
        {
            let point = point(self, first);
            self.commit_name();
            let l = &self.editor.project().layers()[self.selected_index()];
            if !l.visible {
                self.attempted = pos;
                self.hidden = Some(l.id);
                self.error = format!("「{}」は非表示です。", l.name);
                return;
            }
            let priority = theo_core::priority::drawing();
            match if self.state.drawing.mode == "grid" {
                self.editor.begin_grid(point)
            } else {
                self.begin_surface_brush(point, initial_pressure)
            } {
                Ok(()) => {
                    #[cfg(feature = "replay")]
                    replay::count_sample(ui.ctx());
                    self.priority = Some(priority);
                    self.painting = true;
                    self.stroke_write = Some(self.now());
                    self.stroke_saved = false;
                    self.refresh = true;
                    self.error.clear()
                }
                Err(e) => self.error = e.into(),
            }
        }
        #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
        let moved = !moves.is_empty() || delta != Vec2::ZERO;
        let mut previous = if pressed { first } else { pos - delta };
        if self.painting {
            if self.pen.is_none()
                && moves.is_empty()
                && !pressed
                && pointer.is_some()
                && delta != Vec2::ZERO
            {
                moves.push((pos, self.pressure));
            }
            moves.dedup();
            if moves.first() == Some(&(previous, initial_pressure)) {
                moves.remove(0);
            }
            let dt = ui.input(|i| i.stable_dt).max(0.001) * 1000. / moves.len().max(1) as f32;
            for (at, pressure) in moves {
                if !map.visible(canvas_xy(at)) {
                    continue;
                }
                let sample = point(self, at);
                if let Err(e) =
                    self.editor
                        .pen_sample(sample, pressure, 0., at.distance(previous) / zoom / dt)
                {
                    self.error = e.into();
                    break;
                }
                #[cfg(feature = "replay")]
                replay::count_sample(ui.ctx());
                previous = at;
                self.refresh = true;
            }
        }
        if !down {
            self.pressure = None;
            if self.painting {
                self.painting = false;
                self.priority = None;
                if self.editor.finish(false) > 0 {
                    self.changed()
                }
            }
        }
        #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
        if was_painting != self.painting || (self.painting && moved) {
            super::replay::brush::accepted();
        }
        if self.refresh {
            ui.ctx().request_repaint()
        }
    }
    pub(super) fn rename_layer(&mut self) {
        self.show_pane(Tab::Layers);
        self.rename_target = self.editor.project().workspace.selected;
        self.rename = self.editor.project().layers()[self.selected_index()]
            .name
            .clone();
        self.renaming = true;
        self.focus_name = true;
        self.reveal = true;
    }
    pub(super) fn commit_name(&mut self) {
        if !self.renaming {
            return;
        }
        self.renaming = false;
        if !self.rename.trim().is_empty()
            && let Some(layer) = self
                .editor
                .project()
                .layers()
                .iter()
                .find(|l| l.id == self.rename_target && l.name != self.rename)
        {
            self.apply_ops(vec![theo_core::Op::Set(
                layer.uid().at("name"),
                theo_core::Value::Text(self.rename.clone()),
            )]);
        }
    }
    pub(super) fn commit_opacity(&mut self) {
        if let Some(v) = self.opacity.take() {
            let p = self.editor.project();
            if p.layers()
                .iter()
                .any(|l| l.id == p.workspace.selected && p.opacity(l, p.workspace.time) != v)
            {
                motion::opacity(self, v);
            }
        }
    }
    pub(super) fn open_color(&mut self) {
        self.close_brush_menu();
        self.show_pane(Tab::Settings);
        let layer = &self.editor.project().layers()[self.selected_index()];
        self.color_open = self.state.motion.open
            || layer.is_gradient()
            || self.screen_id() == "scene"
            || self.editing_line()
            || self.state.drawing.mode == "囲む"
            || matches!(
                layer.content,
                theo_core::Content::Image | theo_core::Content::Text
            );
    }
    fn settings(&mut self, ui: &mut Ui) {
        self.stage_end(ui);
        if self.color_open {
            ui.spacing_mut().item_spacing.y = 2.;
            ui.horizontal(|ui| {
                ui.strong("色");
                if ui.button("×").on_hover_text("色を閉じる").clicked() {
                    self.color_open = false;
                }
            });
            self.color_settings(ui);
            return;
        }
        self.material_settings(ui);
        let arranging = self.screen_id() == "nodes";
        if arranging
            && self
                .selection()
                .first()
                .is_some_and(|id| id.0 == theo_core::Kind::Object)
        {
            ScrollArea::vertical().show(ui, |ui| self.field_rows(ui));
            return;
        }
        if self.screen_id() == "canvas" && !self.state.motion.open && self.panel_selected() {
            ScrollArea::vertical()
                .min_scrolled_height(0.)
                .show(ui, |ui| self.panel_settings(ui));
            return;
        }
        if (self.spark_selected() && !self.editing_letters())
            || (arranging
                && theo_core::sparks::enabled(
                    &self.editor.project().layers()[self.selected_index()],
                ))
        {
            ScrollArea::vertical()
                .min_scrolled_height(0.)
                .show(ui, |ui| self.spark_settings(ui));
            return;
        }
        self.follow_settings(ui);
        if self.screen_id() != "scene" {
            calculations::settings(self, ui);
        }
        self.part_settings(ui);
        self.cel_settings(ui);
        if self.screen_id() == "past"
            && let Some(size) = self.past.size
        {
            ui.label(
                RichText::new(format!("前の形　{:.1} MB", size as f64 / 1_000_000.)).size(12.),
            );
        }
        if self.screen_id() == "scene" {
            scene::settings(self, ui);
            return;
        }
        // 回す点の選び方と効果は一行に収め、下の項目に場所を残す。
        let pivots = self
            .state
            .scene
            .layer_mode
            .and_then(|_| scene::pivot::layers(self));
        ui.horizontal_wrapped(|ui| {
            if let Some(ids) = pivots {
                scene::pivot::switch(self, ui, &ids);
            }
            if self.screen_id() == "canvas" {
                scene::effect_switch(self, ui);
                self.cover_button(ui);
            }
        });
        if self.screen_id() == "canvas" && scene::drawing_effects(self, ui) {
            return;
        }
        // 囲む道具を持つ間は、時間を開いていても囲み方を選び、囲んだ所を変形できる。
        if self.screen_id() == "canvas" && self.region_settings(ui) {
            return;
        }
        // 文字の道具を持つ間は、時間を開いていても字の大きさと色を変えられる。
        if self.typing() && self.drawing_properties(ui) {
            return;
        }
        if self.state.motion.open {
            motion::target(self, ui);
            // 時間を開いて設定欄が低いときも、見えている高さの中央に項目を送る。
            ScrollArea::vertical()
                .min_scrolled_height(0.)
                .show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 24.;
                    ui.spacing_mut().button_padding.y = 1.;
                    ui.spacing_mut().item_spacing.y = 2.;
                    self.field_rows(ui);
                    self.still_settings(ui);
                });
            return;
        }
        if self.screen_id() == "canvas" && self.fit_target().is_some() {
            ScrollArea::vertical()
                .id_salt("fit-settings")
                .min_scrolled_height(0.)
                .show(ui, |ui| {
                    self.fit_settings(ui);
                    self.paint_settings(ui);
                });
            return;
        }
        self.paint_settings(ui);
    }
    fn paint_settings(&mut self, ui: &mut Ui) {
        if self
            .state
            .selection
            .iter()
            .any(|id| id.0 != theo_core::Kind::Layer)
        {
            if !self.selected_face_settings(ui) {
                self.field_rows(ui);
            }
            return;
        }
        if self.region_settings(ui) || self.drawing_properties(ui) {
            return;
        }
        self.field_rows(ui);
        if !self.painting_height() {
            self.color_settings(ui);
        }
    }
    fn color_settings(&mut self, ui: &mut Ui) {
        let compact = ui.available_height() < 230.;
        if compact {
            ui.spacing_mut().item_spacing.y = 2.;
            ui.spacing_mut().interact_size.y = 24.;
            ui.spacing_mut().button_padding.y = 1.;
        }
        {
            let ws = self.editor.workspace();
            let count = ws.palette.len();
            drawing::wheel(ui, ws, &mut self.hue);
            if ws.palette.len() != count {
                self.flush(None);
            }
            let ws = self.editor.workspace();
            let b = &mut ws.brush;
            ui.horizontal(|ui| {
                if ui.available_width() < 140. {
                    ui.spacing_mut().item_spacing.x = 3.;
                }
                let label = ui.label("色");
                // 横幅が狭くても色番号の末尾まで読めるようにする。
                let swatch = (ui.available_width() - 84.).clamp(12., 32.);
                let (rect, _) = ui.allocate_exact_size(vec2(swatch, 21.), Sense::hover());
                ui.painter().rect_filled(
                    rect,
                    2,
                    Color32::from_rgb(b.color[0], b.color[1], b.color[2]),
                );
                let id = Id::unique("hex");
                if !ui.memory(|m| m.has_focus(id)) && self.hex.is_empty() {
                    self.hex = format!("#{:02X}{:02X}{:02X}", b.color[0], b.color[1], b.color[2]);
                }
                let hex = ui
                    .add(
                        TextEdit::singleline(&mut self.hex)
                            .id(id)
                            .desired_width(76.)
                            .char_limit(7)
                            .align(Align2::LEFT_CENTER),
                    )
                    .labelled_by(label.id);
                #[cfg(feature = "replay")]
                replay::mark("hex", &hex);
                if hex.lost_focus() || !hex.has_focus() {
                    let text = self.hex.trim_start_matches('#');
                    if hex.lost_focus()
                        && !ui.input(|i| i.key_pressed(Key::Escape))
                        && text.len() == 6
                        && let Ok(v) = u32::from_str_radix(text, 16)
                    {
                        b.color = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
                    }
                    self.hex.clear();
                }
            });
            if !ws.colors.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.;
                    for &[r, g, blue] in &ws.colors {
                        let (rect, hit) = ui.allocate_exact_size(
                            Vec2::splat(((ui.max_rect().width() - 25.) / 6.).clamp(13., 23.)),
                            Sense::click(),
                        );
                        ui.painter()
                            .rect_filled(rect, 2, Color32::from_rgb(r, g, blue));
                        ui.painter().rect_stroke(
                            rect,
                            2,
                            Stroke::new(
                                1.,
                                if b.color == [r, g, blue] {
                                    RED
                                } else {
                                    Color32::from_gray(135)
                                },
                            ),
                            StrokeKind::Inside,
                        );
                        let name = format!("#{r:02X}{g:02X}{blue:02X} を描画色にする");
                        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
                        if hit.on_hover_text(name).clicked() {
                            b.color = [r, g, blue];
                        }
                    }
                });
            }
            ui.separator();
        }
        let p = self.editor.project();
        let (w, h) = p.size();
        if compact && ui.available_width() > 235. {
            ui.label(format!(
                "作品サイズ {w} × {h} px　背景  {}",
                if p.white { "白" } else { "透明" }
            ));
            return;
        }
        if ui.available_width() < 155. {
            ui.label(format!("{w} × {h} px"));
        } else {
            ui.label(format!("作品サイズ   {w} × {h} px"));
        }
        ui.label(if p.white {
            "背景   白"
        } else {
            "背景   透明"
        });
    }
}
pub(super) fn tool_slider(ui: &mut Ui, slider: Slider<'_>) -> Response {
    // egui はレールとつまみに共通の背景色を使う。変更をスライダー内に限る。
    let original = ui.style().clone();
    let visuals = ui.visuals_mut();
    visuals.widgets.inactive.bg_fill = Color32::from_gray(116);
    visuals.selection.bg_fill = Color32::from_gray(34);
    visuals.slider_trailing_fill = true;
    ui.style_mut().drag_value_text_style = TextStyle::Body;
    let response = ui.add(slider);
    ui.set_style(original);
    response
}
fn percent(ui: &mut Ui, value: &mut u8, label: &str) -> bool {
    ui.label("不透明度");
    percent_slider(ui, value, None, label)
}
fn percent_slider(ui: &mut Ui, value: &mut u8, heading: Option<Id>, name: &str) -> bool {
    let mut v = (*value as f32 * 100. / 255.).round() as u32;
    let slider = tool_slider(
        ui,
        Slider::new(&mut v, 0..=100)
            .update_while_editing(false)
            .suffix("%"),
    );
    let slider = match heading {
        Some(id) => slider.labelled_by(id),
        None => slider.accessible_name(name),
    };
    #[cfg(feature = "replay")]
    replay::mark(name, &slider);
    if slider.changed() {
        *value = ((v * 255 + 50) / 100) as u8;
        true
    } else {
        false
    }
}
impl TabViewer for Doc {
    type Tab = Tab;
    fn id(&mut self, t: &mut Tab) -> Id {
        Id::unique(("dock", &*t))
    }
    fn scroll_bars(&self, t: &Tab) -> [bool; 2] {
        [
            false,
            *t == Tab::Settings && (self.color_open || self.screen_id() != "scene"),
        ]
    }
    fn title(&mut self, tab: &mut Tab) -> WidgetText {
        tab.name().into()
    }
    fn on_tab_button(&mut self, _t: &mut Tab, r: &Response) {
        if *_t == Tab::Settings && r.clicked() {
            self.beside.request(_t);
        }
        #[cfg(feature = "replay")]
        if *_t == Tab::Settings {
            replay::mark("設定", r);
        }
        #[cfg(feature = "replay")]
        if *_t == Tab::Tools {
            replay::mark("tools-tab", r);
        }
        r.context_menu(|ui| {
            if ui.button("画面配置をリセット").clicked() {
                self.reset_requested = true;
                ui.close();
            }
        });
        #[cfg(test)]
        if *_t == Tab::Tools {
            self.tools_rect = r.rect
        }
    }
    fn on_close(&mut self, t: &mut Tab) -> egui_dock::tab_viewer::OnCloseResponse {
        self.beside.close(t)
    }
    fn is_closeable(&self, t: &Tab) -> bool {
        *t != Tab::Canvas
    }
    fn allowed_in_windows(&self, _: &mut Tab) -> bool {
        false
    }
    fn ui(&mut self, ui: &mut Ui, t: &mut Tab) {
        if let Some(p) = REG.panes.iter().find(|p| p.tab == *t) {
            #[cfg(all(feature = "replay", not(feature = "brush-plain")))]
            let _pane = (*t != Tab::Canvas).then(|| super::replay::brush::timer(2));
            self.receive(ui, t);
            (p.draw)(self, ui)
        }
    }
}
pub(super) fn register(r: &mut Registry) {
    r.screen("canvas", "描く", Doc::canvas);
    r.pane(Tab::Canvas, "作品", Doc::screen);
    r.pane(Tab::Tools, "道具", Doc::tools);
    r.pane(Tab::Settings, "設定", |d, ui| {
        Frame::new().inner_margin(8).show(ui, |ui| d.settings(ui));
    });
    r.pane(Tab::Layers, "レイヤー", |d, ui| {
        Frame::new().inner_margin(5).show(ui, |ui| {
            d.layers(ui);
        });
    });
}
impl Doc {
    fn canvas_size_button(&mut self, ui: &mut Ui) {
        let (w, h) = self.editor.project().size();
        if w == h || self.fitting.trial() {
            return;
        }
        let label = if w > h {
            "作品を縦長にする"
        } else {
            "作品を横長にする"
        };
        let button = ui
            .button("縦横を交換")
            .accessible_name(label)
            .on_hover_text(label);
        if button.clicked() {
            self.swap_axes();
        }
    }
    pub(super) fn swap_axes(&mut self) {
        match self.editor.swap_canvas_axes() {
            Ok(()) => {
                self.fit();
                self.changed();
            }
            Err(e) => self.error = e.into(),
        }
    }
    fn view_actions(&mut self, ui: &mut Ui) {
        let full = bindings::hint(ui.ctx(), "全画面 ", "solo");
        if icon(ui, Icon::Full, "全画面", true)
            .on_hover_text(full)
            .clicked()
        {
            self.solo = true;
        }
        let fit = bindings::hint(ui.ctx(), "全体を表示 ", "fit");
        if !self.state.compare.view.mode().small()
            && icon(ui, Icon::Fit, "全体を表示", true)
                .on_hover_text(fit)
                .clicked()
        {
            self.fit();
        }
        self.pane_menu(ui);
        let size = self.editor.project().size();
        self.state
            .compare
            .view
            .menu(ui, self.state.motion.open, size);
        motion::preset::menu(self, ui);
        scene::add_menu(self, ui);
    }
    fn screen(&mut self, ui: &mut Ui) {
        if matches!(self.screen_id(), "canvas" | "scene")
            && !self.state.compare.view.mode().active()
            && self.state.nodes.show_probe(ui)
        {
            return;
        }
        if !self.solo && matches!(self.screen_id(), "canvas" | "scene") {
            // 一枚だけなら、絵の場所を減らさないよう一行に収める。
            let one_row =
                self.editor.project().stage_ids().len() == 1 && ui.available_width() >= 620.;
            if !one_row {
                self.stage_menu(ui);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                ui.spacing_mut().button_padding.x = TAB_PAD;
                ui.add_space(TAB_PAD);
                let scene = self.screen_id() == "scene";
                if !scene && !self.state.compare.view.mode().active() {
                    self.fit_menu(ui);
                    self.canvas_size_button(ui);
                }
                if scene {
                    scene::view_switch(self, ui);
                }
                if one_row {
                    ui.allocate_ui(vec2(230., 23.), |ui| self.stage_menu(ui));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.available_width() < 290.
                        && Popup::is_id_open(ui.ctx(), Id::unique("scene-add"))
                    {
                        scene::add_menu(self, ui);
                    } else if ui.available_width() < 290. {
                        ui.menu_button("…", |ui| self.view_actions(ui))
                            .response
                            .accessible_name("表示と追加")
                            .on_hover_text("表示と追加");
                    } else {
                        self.view_actions(ui);
                    }
                });
            });
            // 拡大した絵が、上の操作に重なって押す先を奪わないようにする。
            ui.shrink_clip_rect(ui.available_rect_before_wrap());
        }
        if self.screen_id() == "scene" && self.state.compare.view.mode().active() {
            self.canvas(ui);
            return;
        }
        let draw = REG
            .screens
            .iter()
            .find(|s| s.0 == self.screen_id())
            .unwrap_or(&REG.screens[0])
            .1;
        draw(self, ui)
    }
    fn tools(&mut self, ui: &mut Ui) {
        Frame::new().fill(DARK).inner_margin(5).show(ui, |ui| {
            crate::ui::widgets::dark(ui);
            ui.spacing_mut().interact_size.x = 24.;
            ui.spacing_mut().button_padding.x = 0.;
            ui.set_min_width(ui.available_width().floor());
            ui.spacing_mut().item_spacing.y = 4.;
            ui.set_min_height(ui.available_height().floor());
            let total = tool_count();
            let width = ui.available_width() + 4.;
            let columns = ((width / 44.).floor() as usize)
                .max(tool_columns(ui.available_height()).min((width / TOOL_CELL) as usize))
                .clamp(1, total);
            let count = total.div_ceil(columns) as f32;
            let gap = ui.spacing().item_spacing.y;
            let row = ((ui.available_height() + gap) / count - gap)
                .floor()
                .clamp(24., 42.);
            ui.spacing_mut().interact_size.y = row;
            ui.spacing_mut().button_padding.y = 0.;
            ScrollArea::vertical().show(ui, |ui| {
                let tools = REG
                    .tools
                    .iter()
                    .map(|t| (t.key, t.name, Some(t), 0))
                    .chain([
                        (Key::W, "移動", None, 0),
                        (Key::E, "回転", None, 1),
                        (Key::R, "倍率", None, 2),
                    ]);
                ui.spacing_mut().item_spacing.x = 4.;
                let cell = ((ui.available_width() + 4.) / columns as f32 - 4.)
                    .floor()
                    .max(24.);
                ui.horizontal_wrapped(|ui| {
                    for (key, name, tool, mode) in tools {
                        let scene = self.screen_id() == "scene";
                        let id = tool.map_or(["move", "rotate", "scale"][mode], |t| t.id);
                        let binding = bindings::label(ui.ctx(), id);
                        let label = if binding.is_empty() {
                            name.into()
                        } else if matches!(key, Key::E | Key::R) && scene != tool.is_none() {
                            format!(
                                "{}（{}で{}）",
                                name,
                                if scene { "描画中" } else { "3D操作中" },
                                binding
                            )
                        } else {
                            format!("{}（{}）", name, binding)
                        };
                        let active = if scene {
                            tool.is_none() && self.state.scene.mode == mode
                        } else if let Some(active) = self.state.scene.layer_mode {
                            tool.is_none() && active == mode
                        } else if let Some(tool) = tool {
                            if !self.state.drawing.mode.is_empty() {
                                self.state.drawing.mode == tool.id
                            } else if let Some(id) = self.state.tool {
                                id == tool.id
                            } else if self.hand {
                                key == Key::H
                            } else if self.editor.project().workspace.brush.erase {
                                key == Key::E
                            } else {
                                key == Key::B
                            }
                        } else {
                            false
                        };
                        let response = ui
                            .add_sized([cell, row], Button::new(""))
                            .on_hover_text(&label);
                        if active {
                            ui.painter().vline(
                                response.rect.left() + 1.,
                                response.rect.y_range(),
                                Stroke::new(2., RED),
                            );
                        }
                        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
                        let c = response.rect.center();
                        let painter = ui.painter();
                        let scale = ((response.rect.height() - 6.) / 22.).clamp(0., 1.);
                        let line = |points: &[(f32, f32)]| {
                            painter.add(Shape::line(
                                points
                                    .iter()
                                    .map(|&(x, y)| c + vec2(x, y) * scale)
                                    .collect(),
                                Stroke::new(1.4, WHITE),
                            ));
                        };
                        if tool.is_none() {
                            match mode {
                                0 => {
                                    line(&[(-10., 0.), (10., 0.)]);
                                    line(&[(0., -10.), (0., 10.)]);
                                    for k in [-1., 1.] {
                                        line(&[(-3., 7. * k), (0., 10. * k), (3., 7. * k)]);
                                        line(&[(7. * k, -3.), (10. * k, 0.), (7. * k, 3.)]);
                                    }
                                }
                                1 => {
                                    line(&[
                                        (-8., 2.),
                                        (-7., -4.),
                                        (-3., -8.),
                                        (3., -8.),
                                        (8., -4.),
                                        (8., 3.),
                                        (4., 8.),
                                        (-2., 8.),
                                        (-6., 6.),
                                    ]);
                                    line(&[(-11., -3.), (-8., 2.), (-3., -1.)]);
                                }
                                _ => {
                                    line(&[(-9., 0.), (-9., 9.), (0., 9.), (0., 0.), (-9., 0.)]);
                                    line(&[(-3., 3.), (9., -9.)]);
                                    line(&[(1., -9.), (9., -9.), (9., -1.)]);
                                }
                            }
                        } else {
                            match key {
                                Key::K => {
                                    line(&[(-1., -8.), (8., 1.), (0., 9.), (-9., 0.), (-1., -8.)]);
                                    line(&[(-7., 1.), (7., 1.)]);
                                    line(&[(-4., -10.), (0., -6.)]);
                                    painter.circle_filled(c + vec2(9., 7.) * scale, 2., WHITE);
                                }
                                Key::G => {
                                    for i in 0..18 {
                                        let x = c.x + (i as f32 - 8.5) * scale;
                                        painter.line_segment(
                                            [pos2(x, c.y - 7. * scale), pos2(x, c.y + 7. * scale)],
                                            Stroke::new(1.2, Color32::from_gray(255 - i * 13)),
                                        );
                                    }
                                    line(&[
                                        (-10., -8.),
                                        (10., -8.),
                                        (10., 8.),
                                        (-10., 8.),
                                        (-10., -8.),
                                    ]);
                                }
                                Key::T => {
                                    line(&[(-8., -6.), (-8., -9.), (8., -9.), (8., -6.)]);
                                    line(&[(0., -9.), (0., 9.)]);
                                    line(&[(-4., 9.), (4., 9.)]);
                                }
                                Key::I => {
                                    line(&[
                                        (-9., 9.),
                                        (-7., 4.),
                                        (5., -8.),
                                        (8., -5.),
                                        (-4., 7.),
                                        (-9., 9.),
                                    ]);
                                    line(&[(0., -7.), (7., 0.)]);
                                }
                                Key::Q => {
                                    for x in [-1., 1.] {
                                        for y in [-1., 1.] {
                                            line(&[
                                                (4. * x, 8. * y),
                                                (10. * x, 8. * y),
                                                (10. * x, 3. * y),
                                            ]);
                                            line(&[(x, 8. * y), (2. * x, 8. * y)]);
                                        }
                                    }
                                }
                                Key::P => {
                                    for x in [-5., 4.] {
                                        for y in [-5., 4.] {
                                            painter.rect_filled(
                                                Rect::from_center_size(
                                                    c + vec2(x, y) * scale,
                                                    Vec2::splat(6. * scale),
                                                ),
                                                0,
                                                WHITE,
                                            );
                                        }
                                    }
                                }
                                Key::R => line(&[
                                    (-10., -7.),
                                    (10., -7.),
                                    (10., 7.),
                                    (-10., 7.),
                                    (-10., -7.),
                                ]),
                                Key::O => {
                                    painter.circle_stroke(c, 9. * scale, (1.4, WHITE));
                                }
                                Key::U => line(&[
                                    (0., -10.),
                                    (10., -2.),
                                    (6., 9.),
                                    (-6., 9.),
                                    (-10., -2.),
                                    (0., -10.),
                                ]),
                                Key::L => line(&[(-9., 9.), (9., -9.)]),
                                Key::C => {
                                    line(&[
                                        (-10., 8.),
                                        (-6., 7.),
                                        (-3., 4.),
                                        (2., -5.),
                                        (6., -8.),
                                        (10., -8.),
                                    ]);
                                    for p in [vec2(-10., 8.), vec2(10., -8.)] {
                                        painter.circle_filled(c + p * scale, 2., WHITE);
                                    }
                                }
                                Key::V => line(&[
                                    (-7., -10.),
                                    (8., 1.),
                                    (2., 2.),
                                    (6., 9.),
                                    (2., 11.),
                                    (-2., 4.),
                                    (-7., 9.),
                                    (-7., -10.),
                                ]),
                                Key::B => {
                                    line(&[
                                        (-5., 3.),
                                        (6., -10.),
                                        (9., -9.),
                                        (9., -7.),
                                        (-2., 5.),
                                        (-5., 3.),
                                    ]);
                                    line(&[
                                        (-5., 3.),
                                        (-8., 5.),
                                        (-10., 10.),
                                        (-4., 9.),
                                        (-2., 5.),
                                    ]);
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
                                Key::H => line(&[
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
                                _ => {}
                            }
                        }
                        if response.clicked() {
                            if let Some(tool) = tool {
                                self.activate(tool)
                            } else if !scene && mode != 0 && scene::pivot::layers(self).is_some() {
                                self.finish_stroke();
                                self.cancel_mark();
                                self.hand = false;
                                self.state.scene.layer_mode = Some(mode);
                            } else {
                                scene::activate(self, mode)
                            }
                        }
                    }
                });
            });
        });
    }
}
