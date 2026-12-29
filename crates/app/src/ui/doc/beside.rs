use super::*;
use egui_dock::{Node, TabIndex, tab_viewer::OnCloseResponse};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Beside {
    fraction: Option<f32>,
    // 下に開いている欄。元の配置はそのまま保存する。
    settings: Option<bool>,
    #[serde(skip)]
    watching: bool,
    #[serde(skip)]
    split: bool,
    #[serde(skip)]
    closing: Option<Tab>,
    #[serde(skip)]
    floating: Option<Rect>,
    #[serde(skip)]
    visible: Option<Rect>,
    #[serde(skip)]
    drag: Option<(Rect, Pos2)>,
}

impl Beside {
    pub(super) fn used(&self) -> bool {
        self.fraction.is_some() || self.settings.is_some()
    }
    pub(super) fn request(&mut self, tab: &Tab) {
        if *tab == references::tab() {
            self.settings = None;
        } else if (self.watching || self.settings.is_some())
            && matches!(tab, Tab::Layers | Tab::Settings)
        {
            self.settings = Some(*tab == Tab::Settings);
        }
    }
    pub(super) fn covers(&self, point: Option<Pos2>) -> bool {
        self.visible.zip(point).is_some_and(|(r, p)| r.contains(p))
    }
    pub(super) fn close(&mut self, tab: &Tab) -> OnCloseResponse {
        if self.split && (*tab == references::tab() || matches!(tab, Tab::Settings | Tab::Layers)) {
            self.closing = Some(tab.clone());
            OnCloseResponse::Ignore
        } else {
            OnCloseResponse::Close
        }
    }
}

// 右列の既定の組だけを対象にする。下に時間欄などを足しても幅は変えない。
fn column(dock: &DockState<Tab>, split: bool) -> Option<NodeIndex> {
    let tree = dock.main_surface();
    let (bottom, _) = tree.find_tab(&Tab::Layers)?;
    let parent = bottom.parent()?;
    if parent.right() != bottom || !matches!(&tree[parent], Node::Vertical(_)) {
        return None;
    }
    let top = parent.left();
    let (a, b) = if split {
        (references::tab(), Tab::Settings)
    } else {
        (Tab::Settings, references::tab())
    };
    if tree[top].tabs()? != [a]
        || tree[bottom].tabs()? != [Tab::Layers, b]
        || tree[top].is_collapsed()
        || tree[bottom].is_collapsed()
    {
        return None;
    }
    let mut n = parent;
    while let Some(p) = n.parent() {
        if matches!(&tree[p], Node::Horizontal(_)) {
            return (p.right() == n).then_some(parent);
        }
        n = p;
    }
    None
}

fn active(dock: &DockState<Tab>, tab: &Tab) -> bool {
    let tree = dock.main_surface();
    tree.find_tab(tab)
        .is_some_and(|(n, i)| matches!(&tree[n], Node::Leaf(l) if l.active == i))
}

fn exchange(dock: &mut DockState<Tab>, parent: NodeIndex, fraction: f32, second: bool) -> f32 {
    let tree = dock.main_surface_mut();
    let top = parent.left();
    let bottom = parent.right();
    let a = tree[top].tabs().unwrap()[0].clone();
    let b = tree[bottom].tabs().unwrap()[1].clone();
    tree[top].tabs_mut().unwrap()[0] = b;
    if let Node::Leaf(l) = &mut tree[bottom] {
        l.tabs[1] = a;
        l.active = TabIndex(usize::from(second));
    }
    let Node::Vertical(s) = &mut tree[parent] else {
        unreachable!()
    };
    std::mem::replace(&mut s.fraction, fraction)
}

impl Doc {
    pub(super) fn prepare_beside(&mut self, dock: &mut DockState<Tab>, ui: &Ui) -> Option<f32> {
        if self.beside.settings.is_some() && !references::has_preview(self) {
            self.beside.settings = None;
        }
        let state = &mut self.beside;
        state.split = false;
        let Some(parent) = column(dock, false) else {
            state.settings = None;
            state.watching = false;
            state.visible = None;
            return None;
        };
        let shown = active(dock, &references::tab());
        if state.watching && !shown && state.settings.is_none() {
            state.settings = Some(false);
        }
        state.watching = shown;
        let settings = state.settings?;
        if shown && let Some(path) = dock.find_tab(&Tab::Layers) {
            let _ = dock.set_active_tab(path);
        }
        state.watching = false;
        if ui.max_rect().height() < 540. || ui.ctx().content_rect().height() <= 600. {
            return None;
        }
        state.visible = None;
        state.split = true;
        Some(exchange(
            dock,
            parent,
            state.fraction.unwrap_or(0.42),
            settings,
        ))
    }

    pub(super) fn finish_beside(
        &mut self,
        dock: &mut DockState<Tab>,
        ui: &mut Ui,
        old: Option<f32>,
    ) {
        if let Some(old) = old {
            if let Some(parent) = column(dock, true) {
                self.beside.settings = Some(active(dock, &Tab::Settings));
                self.beside.fraction = Some(exchange(dock, parent, old, false));
            } else {
                // タブを移した後は、その並びを使う。
                self.beside.settings = None;
            }
            if let Some(tab) = self.beside.closing.take()
                && let Some(path) = dock.find_tab(&tab)
            {
                dock.remove_tab(path);
                self.beside.settings = None;
                ui.ctx().request_repaint();
            }
            return;
        }
        let standard = column(dock, false).is_some();
        let shown = standard && active(dock, &references::tab());
        if !standard || (shown && !self.beside.watching) {
            self.beside.settings = None;
        } else if self.beside.watching && !shown && self.beside.settings.is_none() {
            self.beside.settings = Some(false);
            ui.ctx().request_repaint();
        }
        self.beside.watching = shown;
        self.beside.visible = None;
        if !shown && self.beside.settings.is_some() && !references::has_preview(self) {
            self.beside.settings = None;
        }
        if !shown && self.beside.settings.is_some() && self.rect.is_positive() {
            if ui.max_rect().height() >= 540. && ui.ctx().content_rect().height() > 600. {
                ui.ctx().request_discard("資料とレイヤーを並べる");
                return;
            }
            self.floating_reference(ui);
        }
    }
}

impl Doc {
    fn floating_reference(&mut self, ui: &mut Ui) {
        let bounds = self.rect.shrink(8.);
        if !bounds.is_positive() {
            return;
        }
        let state = &mut self.beside;
        let width = (bounds.width() * 0.32).clamp(144., 216.);
        let mut r = state
            .floating
            .unwrap_or_else(|| Rect::from_min_size(bounds.min, vec2(width, width * 0.625)));
        let fit = |r: Rect| {
            let size = r.size().min(bounds.size());
            Rect::from_min_size(r.min.clamp(bounds.min, bounds.max - size), size)
        };
        r = fit(r);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let hit = ui.interact(
            r,
            ui.scope_id().with("floating-reference"),
            Sense::click_and_drag(),
        );
        if hit.drag_started()
            && let Some(start) = ui.input(|i| i.pointer.press_origin())
        {
            state.drag = Some((r, start));
        }
        let corner = |rect: Rect, p: Pos2| {
            let left = p.x < rect.center().x;
            let top = p.y < rect.center().y;
            let x = if left { rect.left() } else { rect.right() };
            let y = if top { rect.top() } else { rect.bottom() };
            ((x - p.x).abs() <= 13. && (y - p.y).abs() <= 13.).then_some((left, top))
        };
        if let Some((original, start)) = state.drag {
            if ui.input(|i| i.key_pressed(Key::Escape) || !i.focused) {
                r = original;
                state.drag = None;
            } else if let Some(pos) = hit.interact_pointer_pos() {
                let delta = pos - start;
                r = original;
                if let Some((left, top)) = corner(original, start) {
                    if left {
                        r.min.x = (r.min.x + delta.x).max(bounds.left()).min(r.max.x - 96.);
                    } else {
                        r.max.x = (r.max.x + delta.x).min(bounds.right()).max(r.min.x + 96.);
                    }
                    if top {
                        r.min.y = (r.min.y + delta.y).max(bounds.top()).min(r.max.y - 60.);
                    } else {
                        r.max.y = (r.max.y + delta.y).min(bounds.bottom()).max(r.min.y + 60.);
                    }
                } else {
                    r = r.translate(delta);
                }
            }
            r = fit(r);
            state.floating = Some(r);
            if !hit.dragged() {
                state.drag = None;
            }
        }
        state.visible = Some(r);
        let fade = if self.painting {
            pointer.map_or(1., |p| (r.distance_to_pos(p) / 48.).clamp(0.12, 1.))
        } else {
            1.
        };
        let mut child = ui.new_child(UiBuilder::new().max_rect(r));
        child.set_clip_rect(r);
        child.set_opacity(fade);
        child.painter().rect_filled(r, 0, PANEL);
        references::floating(self, &mut child, r);
        if !self.painting && (hit.hovered() || hit.dragged()) {
            let cursor = match self
                .beside
                .drag
                .or_else(|| pointer.map(|p| (r, p)))
                .and_then(|(rect, p)| corner(rect, p))
            {
                Some((x, y)) if x == y => CursorIcon::ResizeNwSe,
                Some(_) => CursorIcon::ResizeNeSw,
                None if hit.dragged() => CursorIcon::Grabbing,
                None => CursorIcon::Grab,
            };
            ui.ctx().set_cursor_icon(cursor);
            let frame = Stroke::new(1., DARK);
            ui.painter().rect_stroke(r, 0, frame, StrokeKind::Inside);
            for p in [
                r.left_top(),
                r.left_bottom(),
                r.right_top(),
                r.right_bottom(),
            ] {
                ui.painter().circle_filled(p, 3., DARK);
            }
        }
        if hit.clicked() {
            self.visit("references");
        }
    }
}
