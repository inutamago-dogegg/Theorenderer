//! つないだキャンバスを、時間の帯に順に並べる。押すと移り、右端で長さ、引いて順番を変える。
use super::*;
use theo_core::{Edit, Id, Layer};

struct Cut {
    id: Id,
    source: Id,
    name: String,
    from: i64,
    to: i64,
}

impl Doc {
    pub(in crate::ui) fn has_cuts(&self) -> bool {
        let p = self.editor.project();
        !p.cuts(p.selected_stage()).is_empty()
    }
    /// カットを消した後は、後ろを詰める。
    pub(in crate::ui) fn edit_cut(&mut self, edit: &Edit) -> bool {
        let p = self.editor.project();
        let l = &p.layers()[self.selected_index()];
        if !matches!(edit, Edit::Delete) || !l.is_cut() || p.cuts(l.stage).len() < 2 {
            return false;
        }
        let id = l.uid();
        self.change_cut(|d| d.editor.drop_cut(id));
        true
    }
    fn change_cut(&mut self, change: impl FnOnce(&mut Self) -> theo_core::Checked<()>) {
        self.finish_input();
        match change(self) {
            Ok(()) => {
                self.error.clear();
                self.reveal = true;
                self.changed();
            }
            Err(e) => self.error = e.into(),
        }
    }
}

pub(super) fn strip(d: &mut Doc, ui: &mut Ui, total: f64) {
    if !d.has_cuts() {
        return;
    }
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.), Sense::hover());
    let left = r.left() + 175.;
    let zoom = d.state.motion.zoom.max(1.);
    let px = (r.right() - left - 12.).max(1.) * zoom / total as f32;
    let origin = left - d.state.motion.offset;
    let body = Rect::from_min_max(pos2(left - 8., r.top()), r.max);
    let p = d.editor.project();
    let f = fps(p);
    let frame = |t: f64| (t * f).round() as i64;
    let all: Vec<Cut> = p
        .cuts(p.selected_stage())
        .into_iter()
        .filter_map(|l: &Layer| {
            let [a, b] = l.exposure()?;
            let source = l.stage_source()?;
            Some(Cut {
                id: l.uid(),
                source,
                name: p.stage_name(source),
                from: frame(a),
                to: frame(b),
            })
        })
        .collect();
    let selected = p.workspace.selected;
    let now = p.workspace.time;
    let x = |n: i64| origin + (n as f64 / f) as f32 * px;
    ui.painter_at(Rect::from_min_max(r.min, pos2(body.left(), r.bottom())))
        .text(
            r.left_center(),
            Align2::LEFT_CENTER,
            "キャンバス",
            FontId::proportional(13.),
            DARK,
        );
    let g = ui.painter_at(body);
    let escape = ui.input(|i| i.key_pressed(Key::Escape));
    if escape {
        ui.ctx().stop_dragging();
    }
    let (mut jump, mut open, mut resize, mut shift) = (None, None, None, None);
    for (n, cut) in all.iter().enumerate() {
        let block = Rect::from_min_max(
            pos2(x(cut.from), r.top() + 2.),
            pos2(x(cut.to), r.bottom() - 2.),
        );
        let on = cut.id.1 == selected;
        g.rect_filled(block.shrink2(vec2(0.5, 0.)), 2, if on { RED } else { DARK });
        g.with_clip_rect(block.shrink2(vec2(6., 0.)).intersect(body))
            .text(
                pos2(block.left().max(body.left()) + 7., block.center().y),
                Align2::LEFT_CENTER,
                &cut.name,
                FontId::proportional(12.),
                WHITE,
            );
        let hit = ui
            .interact(
                block.intersect(body),
                ui.scope_id().with(("cut", cut.id.1)),
                Sense::click_and_drag(),
            )
            .on_hover_text(&cut.name);
        hit.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}へ移る", cut.name)));
        #[cfg(feature = "replay")]
        crate::ui::replay::mark(&format!("{}へ移る", cut.name), &hit);
        if hit.double_clicked() {
            open = Some(cut.source);
        } else if hit.clicked() {
            jump = Some(cut);
        }
        if (hit.dragged() || hit.drag_stopped())
            && let Some(pos) = hit.interact_pointer_pos()
        {
            // 差し込む所は、ほかの帯の真ん中を越えたかで決める。
            let rest = all.iter().filter(|c| c.id != cut.id);
            let index = rest
                .clone()
                .filter(|c| pos.x > (x(c.from) + x(c.to)) / 2.)
                .count();
            if index != n {
                let edge = rest
                    .clone()
                    .nth(index)
                    .map_or_else(|| all.last().map_or(0, |c| c.to), |c| c.from);
                g.vline(x(edge), r.y_range(), Stroke::new(3., path::GOLD));
                if hit.drag_stopped() {
                    shift = Some((cut.id, index));
                }
            }
        }
        let edge = Rect::from_center_size(
            pos2(block.right() - 2., block.center().y),
            vec2((block.width() * 0.5).clamp(4., 9.), block.height()),
        );
        let grip = ui
            .interact(
                edge.intersect(body),
                ui.scope_id().with(("cut-end", cut.id.1)),
                Sense::drag(),
            )
            .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal);
        if let Some(pos) = grip.interact_pointer_pos()
            && (grip.dragged() || grip.drag_stopped())
        {
            let to = (f64::from(pos.x - origin) / f64::from(px) * f).round() as i64;
            let to = to.max(cut.from + 1);
            g.vline(x(to), r.y_range(), Stroke::new(2., RED));
            if grip.drag_stopped() && to != cut.to {
                resize = Some((cut.id, (to - cut.from) as f64 / f));
            }
        }
    }
    g.vline(origin + now as f32 * px, r.y_range(), Stroke::new(1., RED));
    if escape {
        return;
    }
    if let Some((id, seconds)) = resize {
        d.change_cut(|d| d.editor.set_cut_length(id, seconds));
    } else if let Some((id, index)) = shift {
        d.change_cut(|d| d.editor.move_cut(id, index));
    } else if let Some(source) = open {
        d.open_stage(source);
    } else if let Some(cut) = jump {
        d.select([cut.id]);
        seek(d, cut.from as f64 / f);
    }
}
