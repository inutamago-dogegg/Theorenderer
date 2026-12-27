use super::*;
use egui_dock::{Node, Split};
impl Tab {
    pub(in crate::ui) fn show_label(&self) -> String {
        format!("{}を表示", self.name())
    }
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
    pub(super) fn remember_panes(&mut self, dock: &DockState<Tab>) {
        let tree = dock.main_surface();
        for tab in dock
            .iter_all_tabs()
            .map(|(_, t)| t.clone())
            .filter(|t| *t != Tab::Canvas)
        {
            let Some(path) = dock.find_tab(&tab) else {
                continue;
            };
            let n = path.node;
            let mut place = None;
            if let Some(anchor) = tree[n].tabs().unwrap().iter().find(|x| **x != tab) {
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
                while tree[node].tabs().is_none() {
                    node = node.left();
                }
                let Some(anchor) = tree[node].tabs().unwrap().first() else {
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
        if self.dock.find_tab(&t).is_none() {
            let tree = self.dock.main_surface_mut();
            if let Some(p) = self.places.iter().find(|p| p.tab == t)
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
                let canvas = tree.find_tab(&Tab::Canvas).unwrap().0;
                if t == nodes::tab() {
                    tree.split_below(canvas, 0.65, vec![t.clone()]);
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
            let _ = self.dock.set_active_tab(path);
        }
    }
}
