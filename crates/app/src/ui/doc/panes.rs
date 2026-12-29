use super::*;
use egui_dock::{Node, Split};
impl Tab {
    pub(in crate::ui) fn show_label(&self) -> String {
        format!("{}を表示", self.name())
    }
}
// 欄の描画中に選んだ変更は、描画を終えてから配置へ入れる。
pub(super) enum Change {
    Hide(Tab),
    Reset,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Place {
    tab: Tab,
    anchor: Tab,
    side: Option<Side>,
    fraction: f32,
}
#[derive(Clone, Serialize, Deserialize)]
enum Side {
    Left,
    Right,
    Above,
    Below,
}
impl Doc {
    pub(super) fn change_panes(&mut self) {
        match self.pane_change.take() {
            Some(Change::Hide(t)) => {
                if let Some(path) = self.dock.find_tab(&t) {
                    self.dock.remove_tab(path);
                }
            }
            Some(Change::Reset) => {
                self.dock = initial();
                self.auto_height = 0.49;
                self.beside = Default::default();
                self.places.clear();
            }
            None => (),
        }
    }
    pub(super) fn remember_panes(&mut self, dock: &DockState<Tab>) {
        let tree = dock.main_surface();
        for tab in dock
            .iter_all_tabs()
            .map(|(_, t)| t.clone())
            .filter(|t| *t != Tab::Canvas)
        {
            let Some((n, _)) = tree.find_tab(&tab) else {
                continue;
            };
            let mut place = None;
            let Some(tabs) = tree[n].tabs() else { continue };
            if let Some(anchor) = tabs.iter().find(|x| **x != tab) {
                place = Some(Place {
                    tab: tab.clone(),
                    anchor: anchor.clone(),
                    side: None,
                    fraction: 0.,
                });
            } else if let Some(parent) = n.parent() {
                let sibling = if n.is_left() {
                    parent.right()
                } else {
                    parent.left()
                };
                let mut node = sibling;
                while node.0 < tree.len() && tree[node].tabs().is_none() {
                    node = node.left();
                }
                if node.0 >= tree.len() {
                    continue;
                }
                let Some(anchor) = tree[node].tabs().and_then(|tabs| tabs.first()) else {
                    continue;
                };
                let (side, fraction) = match &tree[parent] {
                    Node::Horizontal(s) => (
                        if n.is_left() { Side::Left } else { Side::Right },
                        s.fraction,
                    ),
                    Node::Vertical(s) => (
                        if n.is_left() {
                            Side::Above
                        } else {
                            Side::Below
                        },
                        s.fraction,
                    ),
                    _ => continue,
                };
                place = Some(Place {
                    tab: tab.clone(),
                    anchor: anchor.clone(),
                    side: Some(side),
                    fraction,
                });
            }
            if let Some(p) = place {
                self.places.retain(|old| old.tab != tab);
                self.places.push(p);
            }
        }
    }
    pub(in crate::ui) fn show_pane(&mut self, t: Tab) {
        self.solo = false;
        // 欄の描画中は DockArea が配置を借りている。描画後に元の配置へ戻す。
        if let Some(pending) = &mut self.pending_panes {
            pending.push(t);
            return;
        }
        if self.dock.main_surface().find_tab(&Tab::Canvas).is_none() {
            self.dock.main_surface_mut().push_to_first_leaf(Tab::Canvas);
        }
        if self.dock.find_tab(&t).is_none() {
            let tree = self.dock.main_surface_mut();
            if let Some(p) = self.places.iter().find(|p| p.tab == t)
                && (p.side.is_none() || (0.0..=1.0).contains(&p.fraction))
                && let Some((node, _)) = tree.find_tab(&p.anchor)
            {
                if let Some(side) = &p.side {
                    let split = match side {
                        Side::Left => Split::Left,
                        Side::Right => Split::Right,
                        Side::Above => Split::Above,
                        Side::Below => Split::Below,
                    };
                    tree.split_tabs(node, split, p.fraction, vec![t.clone()]);
                } else {
                    tree[node].append_tab(t.clone());
                }
            } else {
                let Some((canvas, _)) = tree.find_tab(&Tab::Canvas) else {
                    return;
                };
                if t == nodes::tab() {
                    tree.split_below(canvas, 0.56, vec![t.clone()]);
                } else if t == Tab::Tools {
                    tree.split_left(canvas, 0.056, vec![t.clone()]);
                } else if let Some((side, _)) = tree.find_tab(&if t == Tab::Settings {
                    Tab::Layers
                } else {
                    Tab::Settings
                }) {
                    tree.split_tabs(
                        side,
                        if t == Tab::Settings {
                            Split::Above
                        } else {
                            Split::Below
                        },
                        0.49,
                        vec![t.clone()],
                    );
                } else {
                    tree.split_right(canvas, 0.755, vec![t.clone()]);
                }
            }
        }
        if let Some(path) = self.dock.find_tab(&t) {
            self.beside.request(&t);
            let _ = self.dock.set_active_tab(path);
        }
    }
}
