use super::*;
use theo_core::{Content, Curve, Grant, Origin, fields};
fn name(p: &Project, id: KeyId) -> String {
    let kind = match id.0 {
        K::Layer => "レイヤー",
        K::Object => "物",
        K::Camera => "カメラ",
        K::Binding => "割り当て",
        K::Material => "材質",
        K::Sky => "空",
        K::Light => "キャンバスの光",
        K::EffectUse => "効果",
        K::Key => "キー",
        _ => "設定",
    };
    let n = match p.read_value(&id.at("name")) {
        Ok(V::Text(n)) if !n.is_empty() => n,
        _ => id.1.to_string(),
    };
    format!("{kind} {n}")
}
fn targets(p: &Project) -> Vec<KeyId> {
    let stage = p.selected_stage();
    let scene = p.layers_in(stage).any(|l| l.content == Content::Scene3D);
    let mut ids = vec![];
    for k in [K::Light, K::Object, K::Camera, K::Sky] {
        for i in p.items(k).filter(|i| i.stage == Some(stage)) {
            if !scene || p.read_value(&i.id.at("visible")) == Ok(V::Bool(false)) {
                continue;
            }
            if matches!(k, K::Camera | K::Sky)
                && p.item(stage)
                    .ok()
                    .and_then(|s| s.link(if k == K::Camera { "camera" } else { "sky" }))
                    != Some(i.id)
            {
                continue;
            }
            ids.push(i.id);
        }
    }
    for binding in p.items(K::Binding) {
        if binding.link("object").is_some_and(|o| ids.contains(&o))
            && let Some(m) = binding.link("material")
            && !ids.contains(&m)
        {
            ids.push(m)
        }
    }
    ids.extend(p.layers_in(stage).map(|l| l.uid()));
    let fixed = p.fixed();
    ids.retain(|i| !fixed.contains(i));
    ids
}
fn options(p: &Project, out: &Output, tab: usize) -> Vec<(String, Op)> {
    let mut options = vec![];
    let mut cache = theo_core::Cache::default();
    let frame =
        theo_core::evaluate(p, p.selected_stage(), p.workspace.time.into(), &mut cache).ok();
    let current = |a: &theo_core::Addr| {
        frame
            .as_ref()
            .and_then(|f| f.values.get(a))
            .map(|v| v.value.clone())
            .or_else(|| p.read_value(a).ok())
    };
    let other = out.right.as_ref().and_then(|s| s.data.as_ref());
    for id in targets(p) {
        let label = name(p, id);
        if tab == 4 {
            let Some(m) = &out.left.motion else { continue };
            let (Ok(start), Ok(peak), Some(last)) = (m.start, m.peak, m.curve.last()) else {
                continue;
            };
            let end = m.stop.unwrap_or(last.times[1]);
            if end <= start {
                continue;
            }
            let peak = ((peak - start) / (end - start)).clamp(0.1, 0.9);
            for f in fields::fields_for(id.0) {
                for pair in p.keys(&id.at(f.name)).windows(2) {
                    let mut key = pair[0].clone();
                    if key.value == pair[1].value
                        || !matches!(
                            key.value,
                            V::Number(_) | V::Vec2(_) | V::Vec3(_) | V::Color(_)
                        )
                    {
                        continue;
                    }
                    let curve = Curve::Bezier([[peak * 0.8, 0.], [peak * 0.8 + 0.2, 1.]]);
                    if key.curve == curve {
                        continue;
                    }
                    key.curve = curve;
                    options.push((
                        format!(
                            "{label}の{}　{:.2}～{:.2} 秒の{}で加速",
                            f.label,
                            key.time.seconds(),
                            pair[1].time.seconds(),
                            if peak < 0.5 { "前半" } else { "後半" }
                        ),
                        Op::PutKey(key),
                    ));
                }
            }
            continue;
        }
        let Some(v) = &out.left.data else { continue };
        let mut set = |field: &str, value: V, description: String| {
            let a = id.at(field);
            if current(&a).is_some_and(|old| old != value) {
                options.push((format!("{label}　{description}"), Op::Set(a, value)));
            }
        };
        match (tab, id.0) {
            (0, K::Material | K::Sky | K::Light) => {
                if id.0 == K::Sky
                    && p.read_value(&p.selected_stage().at("clearSky")) == Ok(V::Bool(true))
                {
                    continue;
                }
                let Some(c) = v.palette.get(out.left.color) else {
                    continue;
                };
                let [r, g, b] = c.rgb.map(inspect::srgb);
                for (field, title) in if id.0 == K::Sky {
                    vec![("top", "空の上部"), ("horizon", "地平線付近")]
                } else {
                    vec![("color", "色")]
                } {
                    let Some(V::Color(old)) = current(&id.at(field)) else {
                        continue;
                    };
                    set(
                        field,
                        V::Color([c.rgb[0] as f64, c.rgb[1] as f64, c.rgb[2] as f64, old[3]]),
                        format!("{title}を #{r:02X}{g:02X}{b:02X} に"),
                    );
                }
            }
            (1, K::Light | K::Sky) => {
                let Some(work) = other else { continue };
                let field = if id.0 == K::Sky {
                    "brightness"
                } else {
                    "intensity"
                };
                if let Some(V::Number(n)) = current(&id.at(field)) {
                    let ratio = ((v.mean + 0.01) / (work.mean + 0.01)).clamp(0.25, 4.) as f64;
                    let next = n * ratio;
                    if (next - n).abs() > 0.001 {
                        set(
                            field,
                            V::Number(next),
                            format!("強さを {n:.3} → {next:.3}（{ratio:.2} 倍）"),
                        )
                    }
                }
            }
            (2, K::Camera | K::Object) => {
                let (Ok([x, y, _]), Some([u, w, _])) = (
                    v.features.composition,
                    other.and_then(|o| o.features.composition.ok()),
                ) else {
                    continue;
                };
                let sign = if id.0 == K::Camera { -1. } else { 1. };
                for (field, delta, axis) in
                    [("position.x", x - u, "左右"), ("position.y", w - y, "高さ")]
                {
                    if delta.abs() > 0.001
                        && let Some(V::Number(n)) = current(&id.at(field))
                    {
                        let change = sign * delta as f64;
                        set(
                            field,
                            V::Number(n + change),
                            format!("{axis}を {change:+.3} m"),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    options
}
pub(super) fn choices(d: &mut Doc, ui: &mut Ui, out: &Output, tab: usize, msg: &mut String) {
    if tab == 3 {
        return;
    }
    if matches!(tab, 1 | 2) && out.right.is_none() {
        ui.label("今の絵との差を試すには「左右に並べる」で両方を測ってください。");
        return;
    }
    ui.menu_button("作品で試す", |ui| {
        let p = d.editor.project().clone();
        let opts = options(&p, out, tab);
        if opts.is_empty() {
            ui.label(match tab {
                0 => {
                    "色を変えられる材質、光、空がありません。3Dで加えるか、別の色を選んでください。"
                }
                1 => "強さを変えられる光や明るさの差がありません。光と時刻を確認してください。",
                2 => "構図を変える案がありません。囲む場所を変えるか、3Dの物やカメラを確認してください。",
                _ => "動きの山か、値が変わるキーの組がありません。区間とキーを確認してください。",
            });
        }
        ScrollArea::vertical().max_height(280.).show(ui, |ui| {
            for (label, op) in opts {
                if ui.button(&label).clicked() {
                    let id = p.next_id(K::Variant);
                    let meta = Item::new(id, Some(p.selected_stage())).with("name", V::Text(label));
                    let Some(ops) = crate::ui::motion::edit_values(d, vec![op], false) else {
                        *msg = "この値は試せません。別の項目を選んでください。".into();
                        return;
                    };
                    match d.editor.propose(meta, p.batch(Origin::Screen, ops), &Grant::manual()) {
                        Ok(()) => {
                            d.changed();
                            d.state.compare.open_variant(id);
                            d.visit("compare");
                        }
                        Err(_) => {
                            *msg = "案を作れません。固定した所やキーを確認してください。".into();
                        }
                    }
                    ui.close();
                }
            }
        });
    });
}
#[cfg(test)]
#[test]
fn trace_only_painted_pixel() {
    let mut e = Editor::new(Project::new("線".into(), 128, 128).unwrap());
    e.workspace().brush.diameter = 12.;
    e.begin([64., 64.]).unwrap();
    e.finish(false);
    let p = e.project();
    assert_eq!(trace(p, [0.5, 0.5]), vec![p.layers()[0].uid()]);
    assert!(trace(p, [0.1, 0.1]).is_empty());
}
fn trace(p: &Project, [x, y]: [f64; 2]) -> Vec<KeyId> {
    let (w, h) = p.size();
    let stage = p.selected_stage();
    let mut ids = vec![];
    let mut cache = theo_core::Cache::default();
    let Ok(f) = theo_core::evaluate(p, stage, p.workspace.time.into(), &mut cache) else {
        return ids;
    };
    let at = [x * w as f64, y * h as f64];
    for l in p.layers_in(stage) {
        if p.layer_opacity(f, l).unwrap_or(0) == 0 {
            continue;
        }
        let hit = match &l.content {
            Content::Raster => l.pixel((at[0] as u32).min(w - 1), (at[1] as u32).min(h - 1))[3] > 0,
            Content::Vector(lines) => {
                theo_core::drawing::pixel(
                    &theo_core::drawing::at_frame(
                        lines,
                        theo_core::drawing::frame_number(p, p.workspace.time),
                    ),
                    at,
                )[3] > 0
            }
            Content::Scene3D => true,
            _ => false,
        };
        if hit {
            ids.push(l.uid())
        }
    }
    if ids
        .iter()
        .any(|&id| p.layer(id).is_ok_and(|l| l.content == Content::Scene3D))
    {
        let files = p
            .items(K::Object)
            .filter(|o| o.stage == Some(stage))
            .filter_map(|o| o.link("model"))
            .filter_map(|a| {
                Some((
                    a,
                    std::sync::Arc::new(fs::read(p.asset_file(a).ok()?.path()).ok()?),
                ))
            })
            .collect();
        if let Ok(scene) = render::scene::Scene::from_frame(f, w, h, &files)
            && let Some(object) = scene.pick(x as f32, y as f32)
        {
            ids.push(object);
            for b in p
                .items(K::Binding)
                .filter(|b| b.link("object") == Some(object))
            {
                ids.push(b.id);
                ids.extend(b.link("material"));
            }
            ids.extend(
                p.items(K::Light)
                    .filter(|l| {
                        l.stage == Some(stage)
                            && p.read_value(&l.id.at("visible")) != Ok(V::Bool(false))
                    })
                    .map(|l| l.id),
            );
        } else {
            ids.extend(p.item(stage).ok().and_then(|s| s.link("sky")))
        }
    }
    for e in p.items(K::EffectUse) {
        if ["object", "layer"]
            .iter()
            .any(|k| e.link(k).is_some_and(|id| ids.contains(&id)))
            && p.read_value(&e.id.at("enabled")) != Ok(V::Bool(false))
        {
            ids.push(e.id)
        }
    }
    ids
}
impl Study {
    pub(in crate::ui::references) fn trace(&mut self, d: &Doc, pt: [f64; 2], time: f64) {
        let p = d.editor.project().clone();
        self.trace_ids.clear();
        self.work_time = Some(p.workspace.time);
        self.stamp = Some((time, d.revision));
        self.msg.clear();
        self.tracing = Some(thread::spawn(move || trace(&p, pt)));
    }
    pub(super) fn links(&mut self, d: &mut Doc, ui: &mut Ui) {
        if self.tracing.as_ref().is_some_and(|j| j.is_finished()) {
            self.trace_ids = self.tracing.take().unwrap().join().unwrap_or_default();
            if self.trace_ids.is_empty() {
                self.msg = "レイヤーが見つかりません。描いた線や物の上を押してください。".into();
            }
        }
        if self.tracing.is_some() {
            ui.spinner()
                .accessible_name("レイヤーと物を検索中")
                .on_hover_text("レイヤーと物を検索中");
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        if self.trace_ids.is_empty() {
            return;
        }
        let p = d.editor.project().clone();
        ui.horizontal_wrapped(|ui| {
            ui.label("この位置の編集対象とキー");
            for &id in &self.trace_ids {
                if ui.button(name(&p, id)).clicked() {
                    d.select([id]);
                    d.state.screen = Some(if id.0 == K::Object { "scene" } else { "canvas" })
                }
                for f in fields::fields_for(id.0) {
                    for k in p.keys(&id.at(f.name)) {
                        if ui
                            .button(format!("{}のキー {:.3} 秒", f.label, k.time.seconds()))
                            .clicked()
                        {
                            d.select([id]);
                            d.state.playing = false;
                            crate::ui::motion::seek(d, k.time.seconds());
                            d.state.screen =
                                Some(if id.0 == K::Object { "scene" } else { "canvas" })
                        }
                    }
                }
            }
        });
    }
}
