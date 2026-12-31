use super::*;
use theo_core::Frame;

const WATCH: &str = "watchedPorts";
const TERMINAL: &str = "watchedInput";

pub(super) fn name(p: &Project, a: &Addr) -> String {
    let field = lookup(a).map_or("値", |f| f.label);
    if a.0.0 == K::Node
        && let Ok(i) = p.item(a.0)
    {
        return format!("{} {}・{field}", spec(i).1, i.id.1);
    }
    match p.read_value(&a.0.at("name")) {
        Ok(V::Text(t)) if !t.is_empty() => format!("{t}・{field}"),
        _ => field.into(),
    }
}

fn readout(v: &V) -> String {
    match v {
        V::Number(x) => x.to_string(),
        V::Int(x) => x.to_string(),
        V::Vec2([x, y]) => format!("({x}, {y})"),
        V::Vec3([x, y, z]) => format!("({x}, {y}, {z})"),
        V::Color(c) => {
            let [r, g, b, a] = c.map(|x| (x * 255.).round() as u8);
            format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
        }
        V::Grid { width, points } => format!("幅 {width}・{}点", points.len()),
        V::Points(points) => {
            let (lo, hi) = points
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p[0]), hi.max(p[0]))
                });
            format!("幅 {}・{}点", (hi - lo).max(0.), points.len())
        }
        V::List(ids) => format!("{}個", ids.len()),
        V::Time(t) => format!("{} 秒", t.seconds()),
        _ => "値なし".into(),
    }
}

fn watched(i: &Item) -> impl Iterator<Item = &str> {
    match i.values.get(WATCH) {
        Some(V::Text(t)) => t.as_str(),
        _ => "",
    }
    .split_whitespace()
}

fn toggle(p: &Project, a: &Addr) -> Option<(bool, Op)> {
    if a.0.0 == K::Node {
        let mut keys: Set<_> = watched(p.item(a.0).ok()?).collect();
        let pinned = keys.remove(a.1.as_str());
        if !pinned {
            keys.insert(a.1.as_str());
        }
        Some((
            pinned,
            Op::Set(
                a.0.at(WATCH),
                V::Text(keys.into_iter().collect::<Vec<_>>().join(" ")),
            ),
        ))
    } else {
        let (id, _, _) = edges(p).find(|(_, _, to)| *to == a)?;
        let pinned = matches!(p.item(id).ok()?.values.get(TERMINAL), Some(V::Bool(true)));
        Some((pinned, Op::Set(id.at(TERMINAL), V::Bool(!pinned))))
    }
}

// 下流の同じ型の終点だけを、表示用の写しで途中の値に差し替える。
fn picture(p: &Project, f: &Frame, a: &Addr) -> Option<Project> {
    let clock = V::Number(f.time.seconds());
    let value = if a.1 == "clock" && !edges(p).any(|(_, _, to)| to == a) {
        &clock
    } else {
        &f.values.get(a)?.value
    };
    if a.0.0 != K::Node {
        return Some(p.clone());
    }
    let mut downstream = Map::<KeyId, Vec<_>>::new();
    for (wire, from, to) in edges(p).filter(|(_, from, _)| from.1 == "out") {
        downstream.entry(from.0).or_default().push((wire, from, to));
    }
    let mut pending = vec![a.0];
    let mut seen = Set::new();
    let mut ops = vec![];
    let mut found = false;
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        for (wire, from, to) in downstream.remove(&id).unwrap_or_default() {
            if to.0.0 == K::Node {
                pending.push(to.0);
            } else if f
                .values
                .get(from)
                .is_some_and(|r| std::mem::discriminant(&r.value) == std::mem::discriminant(value))
            {
                found = true;
                if from == a {
                    continue;
                }
                if a.1 == "out" {
                    ops.push(Op::Set(wire.at("from"), V::Address(a.clone())));
                } else {
                    ops.push(Op::Remove(wire));
                    let mut value = value.clone();
                    if let V::Number(x) = &mut value {
                        *x *= wire_scale(to);
                    }
                    value = p.kept_color(to, p.light_color(a, value));
                    ops.push(Op::Set(to.clone(), value));
                }
            }
        }
    }
    if !found {
        return None;
    }
    if ops.is_empty() {
        return Some(p.clone());
    }
    let mut trial = Editor::new(p.clone());
    trial.manual(ops).ok()?;
    Some(trial.project().clone())
}

#[derive(Default)]
pub(super) struct Probe {
    hover: Option<(Addr, Rect)>,
    large: Option<(Addr, String)>,
    images: Map<Addr, Picture>,
}
struct Picture {
    stamp: u64,
    time: theo_core::Time,
    pending: Option<Project>,
    texture: Option<TextureId>,
    used: bool,
    failed: bool,
    aspect: f32,
}

impl State {
    pub(in crate::ui) fn update_probes(&mut self, gpu: &Gpu, ctx: &Context) {
        self.probe.images.retain(|_, pic| {
            if !std::mem::take(&mut pic.used) {
                if let Some(id) = pic.texture.take() {
                    gpu.state.renderer.write().free_texture(&id);
                }
                return false;
            }
            if let Some(p) = &pic.pending {
                match gpu.image(p, false, &mut pic.texture) {
                    Ok(false) => {}
                    result => {
                        pic.failed = result.is_err();
                        pic.pending = None;
                    }
                }
                ctx.request_repaint();
            }
            true
        });
    }
    pub(in crate::ui) fn release_probes(&mut self, gpu: &Gpu) {
        self.probe.close();
        for pic in std::mem::take(&mut self.probe.images).into_values() {
            if let Some(id) = pic.texture {
                gpu.state.renderer.write().free_texture(&id);
            }
        }
    }
    pub(in crate::ui) fn show_probe(&mut self, ui: &mut Ui) -> bool {
        let Some((a, title)) = self.probe.large.clone() else {
            return false;
        };
        ui.horizontal(|ui| {
            if ui.button("作品に戻る").clicked() {
                self.probe.large = None;
                ui.ctx().request_repaint();
            }
            ui.label(title);
        });
        let r = ui.available_rect_before_wrap();
        ui.allocate_rect(r, Sense::hover());
        ui.painter()
            .rect_filled(r, 0, ui.visuals().extreme_bg_color);
        if let Some(pic) = self.probe.images.get(&a) {
            pic.paint(ui, r);
        }
        true
    }
}
impl Picture {
    fn paint(&self, ui: &Ui, r: Rect) {
        if self.failed {
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                "絵なし",
                FontId::proportional(12.),
                ui.visuals().error_fg_color,
            );
        } else if let Some(id) = self.texture {
            let h = r.height().min(r.width() / self.aspect);
            ui.painter().image(
                id,
                Rect::from_center_size(r.center(), vec2(h * self.aspect, h)),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
    }
}

impl Probe {
    pub(super) fn close(&mut self) {
        self.hover = None;
        self.large = None;
    }

    fn request(&mut self, ui: &Ui, p: &Project, f: &Frame, a: &Addr) -> &Picture {
        let (w, h) = p.size();
        let pic = self.images.entry(a.clone()).or_insert_with(|| Picture {
            stamp: f.render_stamp().wrapping_sub(1),
            time: f.time,
            pending: None,
            texture: None,
            used: true,
            failed: false,
            aspect: w as f32 / h as f32,
        });
        pic.used = true;
        if pic.stamp != f.render_stamp() || pic.time != f.time {
            pic.stamp = f.render_stamp();
            pic.time = f.time;
            pic.aspect = w as f32 / h as f32;
            pic.pending = picture(p, f, a);
            pic.failed = pic.pending.is_none();
            ui.ctx().request_repaint();
        }
        pic
    }

    fn card(&mut self, ui: &mut Ui, ch: &mut Changes<'_>, f: &Frame, a: &Addr, pinned: bool) {
        let p = ch.p;
        let title = name(p, a);
        let clock = a.1 == "clock" && !edges(p).any(|(_, _, to)| to == a);
        let time = V::Number(f.time.seconds());
        let v = if clock {
            Some(&time)
        } else {
            f.values.get(a).map(|r| &r.value)
        };
        ui.horizontal(|ui| {
            if let Some(V::Color(c)) = v {
                let [r, g, b, alpha] = c.map(|x| (x * 255.).round() as u8);
                let (rct, _) = ui.allocate_exact_size(Vec2::splat(18.), Sense::hover());
                ui.painter()
                    .rect_filled(rct, 3, Color32::from_rgba_unmultiplied(r, g, b, alpha));
            }
            let text = v.map_or_else(|| "値なし".into(), readout);
            ui.add_sized([94., 24.], Label::new(text.as_str()).truncate())
                .on_hover_text(text);
            if let Some((active, op)) = toggle(p, a)
                && (pinned || !active)
                && ui.button(if active { "外す" } else { "留める" }).clicked()
            {
                ch.ops.push(op);
                self.hover = None;
            }
        });
        if v.is_some() && (ch.purpose != 0 || pinned || a.1 == "out") {
            let pic = self.request(ui, p, f, a);
            if !pic.failed
                && ui
                    .horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(54., 32.), Sense::hover());
                        pic.paint(ui, r);
                        ui.button("大きく見る").clicked()
                    })
                    .inner
            {
                self.large = Some((a.clone(), title));
                self.hover = None;
                ui.ctx().request_repaint();
            }
        }
    }

    pub(super) fn strip(
        &mut self,
        ui: &mut Ui,
        ch: &mut Changes<'_>,
        f: &Frame,
        nodes: &[&Item],
        wires: &Map<Addr, (KeyId, Addr)>,
    ) {
        if let Some((a, _)) = self.large.clone() {
            if f.values.contains_key(&a) {
                self.request(ui, ch.p, f, &a);
            } else {
                self.large = None;
            }
        }
        let mut pins: Vec<_> = nodes
            .iter()
            .flat_map(|i| watched(i).map(move |k| i.id.at(k)))
            .collect();
        pins.extend(
            wires
                .iter()
                .filter(|(a, (id, _))| {
                    a.0.0 != K::Node
                        && ch
                            .p
                            .item(*id)
                            .is_ok_and(|i| matches!(i.values.get(TERMINAL), Some(V::Bool(true))))
                })
                .map(|(a, _)| a.clone()),
        );
        if pins.is_empty() {
            return;
        }
        ScrollArea::horizontal()
            .id_salt("watched-ports")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(8.);
                    for a in pins {
                        ui.push_id(&a, |ui| {
                            ui.vertical(|ui| {
                                ui.add(Label::new(name(ch.p, &a)).truncate());
                                self.card(ui, ch, f, &a, true);
                            });
                        });
                        ui.separator();
                    }
                });
            });
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        ch: &mut Changes<'_>,
        f: &Frame,
        rect: Rect,
        over: bool,
        hit: Option<Addr>,
    ) -> bool {
        let Some(pointer) = ui.input(|i| i.pointer.hover_pos()).filter(|_| over) else {
            self.hover = None;
            return false;
        };
        let inside = self
            .hover
            .as_ref()
            .is_some_and(|(_, r)| r.contains(pointer));
        if !inside
            && let Some(a) = hit
            && !self
                .hover
                .as_ref()
                .is_some_and(|(old, r)| *old == a && r.expand(9.).contains(pointer))
        {
            let size = vec2(
                192.,
                if ch.purpose == 0 && a.1 != "out" {
                    56.
                } else {
                    92.
                },
            )
            .min(rect.size());
            let x = if pointer.x + size.x + 6. < rect.right() {
                pointer.x + 5.
            } else {
                pointer.x - size.x - 5.
            };
            let at = pos2(x, pointer.y - 20.).clamp(rect.min, (rect.max - size).max(rect.min));
            self.hover = Some((a, Rect::from_min_size(at, size)));
        } else if !inside
            && !self
                .hover
                .as_ref()
                .is_some_and(|(_, r)| r.expand(8.).contains(pointer))
        {
            self.hover = None;
        }
        let Some((a, r)) = self.hover.clone() else {
            return false;
        };
        ui.painter().rect_filled(r, 5., ui.visuals().window_fill);
        ui.painter()
            .rect_stroke(r, 5., ui.visuals().window_stroke, StrokeKind::Inside);
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("probe", &a))
                .max_rect(r.shrink(4.))
                .layout(Layout::top_down(Align::Min)),
        );
        child.shrink_clip_rect(r);
        child.add(Label::new(name(ch.p, &a)).truncate());
        self.card(&mut child, ch, f, &a, false);
        r.contains(pointer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use theo_core::{Grant, Origin};

    fn frame(p: &Project, seconds: f64) -> Frame {
        let mut cache = theo_core::Cache::default();
        theo_core::evaluate(p, p.selected_stage(), seconds.into(), &mut cache).unwrap();
        cache.into_frame().unwrap()
    }

    #[test]
    fn following_time_before_a_multiply_leaves_the_export_value_alone() {
        let mut e = Editor::new(Project::new("線".into(), 96, 64).unwrap());
        let p = e.project();
        let opacity = p.layers()[0].uid().at("opacity");
        let mut ch = Changes::new(p, p.selected_stage());
        let time = ch.add("time", Pos2::ZERO, 0.);
        let scale = ch.add("multiply", pos2(200., 0.), 0.);
        ch.ops.push(Op::Set(scale.at("other"), V::Number(0.25)));
        ch.link(time.at("out"), scale.at("input"));
        ch.link(scale.at("out"), opacity.clone());
        let ops = ch.ops;
        e.manual(ops).unwrap();
        let p = e.project();
        for t in [0.5, 1.] {
            let f = frame(p, t);
            let preview = picture(p, &f, &time.at("out")).unwrap();
            assert_eq!(
                frame(&preview, t).values[&opacity].value,
                V::Number(255. * t)
            );
            assert_eq!(frame(p, t).values[&opacity].value, V::Number(63.75 * t));
        }
    }

    #[test]
    fn copied_box_keeps_its_own_pins_when_a_variant_changes_the_input() {
        let mut e = Editor::new(Project::new("色".into(), 96, 64).unwrap());
        let p = e.project();
        let stage = p.selected_stage();
        let mut ch = Changes::new(p, stage);
        let id = ch.add("constant", Pos2::ZERO, 12.);
        let ops = ch.ops;
        e.manual(ops).unwrap();
        for k in ["input", "out"] {
            let (_, op) = toggle(e.project(), &id.at(k)).unwrap();
            e.manual(vec![op]).unwrap();
        }
        let mut ch = Changes::new(e.project(), stage);
        let ids = ch.paste(&[e.project().item(id).unwrap().clone()], vec2(220., 0.));
        let copy = *ids.first().unwrap();
        let ops = ch.ops;
        e.manual(ops).unwrap();
        let (_, remove) = toggle(e.project(), &id.at("input")).unwrap();
        e.manual(vec![remove]).unwrap();
        let p = e.project();
        let variant = p.next_id(K::Variant);
        let batch = p.batch(
            Origin::Screen,
            vec![Op::Set(copy.at("input"), V::Number(24.))],
        );
        e.propose(Item::new(variant, Some(stage)), batch, &Grant::manual())
            .unwrap();
        let overlay = e.project().variant(variant).unwrap().overlay().unwrap();
        assert!(watched(overlay.item(copy).unwrap()).eq(["input", "out"]));
        assert!(watched(overlay.item(id).unwrap()).eq(["out"]));
        let f = frame(&overlay, 0.);
        assert_eq!(f.values[&copy.at("out")].value, V::Number(24.));
        assert_eq!(f.values[&id.at("out")].value, V::Number(12.));
    }
}
