use super::*;
use theo_core::{Content, Frame, formula};
pub(super) const KEYS: [&str; 4] = ["motion", "geometry", "material", "composite"];
#[derive(Default)]
pub(super) struct View {
    target: Option<Addr>,
    pan: Vec2,
    zoom: f32,
    selected: Set<KeyId>,
    wire: Option<KeyId>,
    editing: Option<KeyId>,
}
impl State {
    pub(super) fn switch(&mut self, to: usize) {
        if self.purpose == to {
            return;
        }
        self.cancel_drag();
        self.checking = None;
        self.search = None;
        self.message.clear();
        let mut view = self.views.remove(&to).unwrap_or_default();
        std::mem::swap(&mut self.target, &mut view.target);
        std::mem::swap(&mut self.pan, &mut view.pan);
        std::mem::swap(&mut self.zoom, &mut view.zoom);
        std::mem::swap(&mut self.selected, &mut view.selected);
        std::mem::swap(&mut self.selected_wire, &mut view.wire);
        std::mem::swap(&mut self.editing, &mut view.editing);
        self.views.insert(self.purpose, view);
        self.purpose = to;
        self.fit = self.zoom == 0.;
        if self.fit {
            self.zoom = 1.
        }
    }
}
pub(super) fn of_node(i: &Item) -> usize {
    if let Some(V::Choice(t)) = i.values.get("purpose") {
        KEYS.iter().position(|k| *k == t.as_str()).unwrap_or(0)
    } else {
        0
    }
}
pub(super) fn of_target(p: &Project, a: &Addr) -> usize {
    if let Some(i) = edges(p)
        .find(|(_, _, b)| *b == a)
        .and_then(|(_, from, _)| p.item(from.0).ok())
        .filter(|i| i.id.0 == K::Node)
    {
        return of_node(i);
    }
    match a.0.0 {
        K::Material | K::Binding => 2,
        K::EffectUse | K::Effect => 3,
        K::Object if a.1.starts_with("scale.") => 1,
        _ => 0,
    }
}
fn choose(s: &mut State, p: &Project, a: Addr) {
    s.switch(of_target(p, &a));
    s.target = Some(a);
    s.fit = true;
}
pub(super) fn bar(ui: &mut Ui, s: &mut State, ch: &mut Changes<'_>, f: &Frame) {
    let p = ch.p;
    ui.horizontal_wrapped(|ui| {
        for (k, name) in ["値", "形", "材質", "効果"].into_iter().enumerate() {
            if ui.selectable_label(s.purpose == k, name).clicked() {
                s.switch(k)
            }
        }
        if s.editing.is_some() {
            return;
        }
        if s.purpose == 3 {
            fade(ui, s, ch, f);
            return;
        }
        let (kind, key, label) = match s.purpose {
            1 => (K::Object, "scale.y", "縦の大きさ"),
            2 => (K::Material, "color", "材質の色"),
            _ => (K::Object, "position.y", "高さ"),
        };
        ui.menu_button(label, |ui| {
            let mut found = false;
            ScrollArea::vertical().max_height(210.).show(ui, |ui| {
                for i in p
                    .items(kind)
                    .filter(|i| i.stage.is_none_or(|v| v == ch.stage))
                {
                    found = true;
                    let name = match i.values.get("name") {
                        Some(V::Text(t)) if !t.is_empty() => t.clone(),
                        _ => format!("{label} {}", i.id.1),
                    };
                    if ui.button(name).clicked() {
                        choose(s, p, i.id.at(key));
                        ui.close();
                    }
                }
            });
            if !found {
                ui.weak(if kind == K::Material {
                    "先に物体に材質を付けます"
                } else {
                    "先に物体を置きます"
                });
            }
        });
    });
    s.selected.retain(|id| {
        p.item(*id)
            .is_ok_and(|i| i.stage == Some(ch.stage) && of_node(i) == s.purpose)
    });
    if s.target.as_ref().is_some_and(|a| p.read_value(a).is_err()) {
        s.target = None
    }
}
fn fade(ui: &mut Ui, s: &mut State, ch: &mut Changes<'_>, f: &Frame) {
    let p = ch.p;
    let active = p.items(K::EffectUse).find(|i| {
        i.stage == Some(ch.stage)
            && i.link("object").is_none()
            && i.link("effect")
                .and_then(|id| p.item(id).ok())
                .is_some_and(|e| matches!(e.values.get("type"),Some(V::Text(t)) if t=="fade"))
    });
    let current = active.and_then(|i| i.link("layer"));
    let title = match active {
        None => "薄くする対象".into(),
        Some(_) => current
            .and_then(|id| p.layer(id).ok())
            .map_or_else(|| "画面全体".into(), |l| l.name.clone()),
    };
    ui.menu_button(title, |ui| {
        let mut pick = |ui: &mut Ui, to: Option<KeyId>, name: String| {
            if ui
                .selectable_label(active.is_some() && current == to, name)
                .clicked()
            {
                let id = if let Some(i) = active {
                    ch.ops.push(Op::Set(i.id.at("layer"), V::Ref(to)));
                    i.id
                } else {
                    let effect = p.next_id(K::Effect);
                    let id = p.next_id(K::EffectUse);
                    ch.ops.push(Op::Create(
                        Item::new(effect, None)
                            .with("type", V::Text("fade".into()))
                            .with("name", V::Text("薄くする".into()))
                            .with("strength", V::Number(0.5)),
                    ));
                    ch.ops.push(Op::Create(
                        Item::new(id, Some(ch.stage))
                            .with("effect", V::Ref(Some(effect)))
                            .with("layer", V::Ref(to)),
                    ));
                    id
                };
                s.target = Some(id.at("strength"));
                s.fit = true;
                ui.close();
            }
        };
        pick(ui, None, "画面全体".into());
        ScrollArea::vertical().max_height(210.).show(ui, |ui| {
            for l in p.layers_in(ch.stage) {
                let kind = if matches!(l.content, Content::Text) {
                    "文字"
                } else {
                    "層"
                };
                pick(ui, Some(l.uid()), format!("{kind}　{}", l.name));
            }
        });
    });
    if let Some(i) = active {
        let a = i.id.at("strength");
        if s.target.is_none() {
            s.target = Some(a.clone());
            s.fit = true;
        }
        let enabled = f
            .values
            .get(&i.id.at("enabled"))
            .is_some_and(|v| v.value == V::Bool(true));
        let mut on = enabled;
        if ui.checkbox(&mut on, "薄くする").changed() {
            ch.ops.push(Op::Set(i.id.at("enabled"), V::Bool(on)))
        }
        if !edges(p).any(|(_, _, to)| to == &a)
            && let Some(V::Number(v)) = f.values.get(&a).map(|v| &v.value)
        {
            let mut value = *v;
            if ui
                .add(Slider::new(&mut value, 0.0..=1.0).text("強さ"))
                .changed()
            {
                ch.ops.push(Op::Set(a, V::Number(value)))
            }
        }
    }
}
pub(super) struct Check {
    id: KeyId,
    stamp: u64,
    time: theo_core::Time,
    source: String,
    task: std::thread::JoinHandle<bool>,
}

fn check_source(
    ctx: Context,
    p: &Project,
    id: KeyId,
    source: String,
    f: &Frame,
) -> std::io::Result<std::thread::JoinHandle<bool>> {
    let mut trial = Editor::new(p.clone());
    let stage = f.stage;
    let time = f.time;
    std::thread::Builder::new().spawn(move || {
        let ok = trial
            .manual(vec![Op::Set(id.at("source"), V::Text(source))])
            .is_ok()
            && theo_core::evaluate(
                trial.project(),
                stage,
                time,
                &mut theo_core::Cache::default(),
            )
            .is_ok();
        ctx.request_repaint();
        ok
    })
}
pub(super) fn editor(ui: &mut Ui, s: &mut State, ch: &mut Changes<'_>, f: &Frame) -> bool {
    let Some(id) = s.editing else {
        s.checking = None;
        return false;
    };
    let Some(V::Text(saved)) =
        ch.p.item(id)
            .ok()
            .filter(|i| i.stage == Some(ch.stage))
            .and_then(|i| i.values.get("source"))
    else {
        s.editing = None;
        return false;
    };
    if let Some(check) = s.checking.take() {
        if check.id != id || check.stamp != f.render_stamp() {
            s.message = "作品が変わりました。下書きを残しました。もう一度反映してください。".into();
        } else if !check.time.compare(f.time).is_eq() {
            s.message =
                "時刻が変わりました。下書きを残しました。再生を止めてもう一度反映してください。"
                    .into();
        } else if check.task.is_finished() {
            if check.task.join().unwrap_or(false) {
                ch.ops.push(Op::Set(id.at("source"), V::Text(check.source)));
                return true;
            }
            s.message="つないだ先で使えない値です。絵と下書きを残しました。出力の範囲を確かめてください。".into();
        } else {
            ui.label("つないだ先の値を確かめています");
            if !ui.button("中止").clicked() {
                s.checking = Some(check);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(16));
            return true;
        }
    }
    let src = s.drafts.entry(id).or_insert_with(|| saved.clone());
    let input = match f.values.get(&id.at("input")).map(|r| &r.value) {
        Some(V::Number(x)) => *x,
        _ => 0.,
    };
    ScrollArea::vertical().show(ui, |ui| {
        if !s.message.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, &s.message);
        }
        s.shaders
            .entry(id)
            .or_default()
            .show(ui, ch.p, f, id, input as f32);
        ui.label("HLSL　入力 x　四則演算・sin・cos・abs・frac・saturate");
        let response = ui.add(
            TextEdit::multiline(src)
                .id(Id::unique(("nodes.source", &f.project, id)))
                .code_editor()
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        if response.changed() {
            s.message.clear();
        }
        let result = formula::run(src, input);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(result.is_ok(), Button::new("絵に反映"))
                .clicked()
            {
                if *src == *saved {
                    s.editing = None;
                } else {
                    let task = check_source(ui.ctx().clone(), ch.p, id, src.clone(), f);
                    match task {
                        Ok(task) => {
                            s.message.clear();
                            s.checking = Some(Check {
                                id,
                                stamp: f.render_stamp(),
                                time: f.time,
                                source: src.clone(),
                                task,
                            });
                        }
                        Err(_) => {
                            s.message =
                                "計算を始められません。下書きを残しました。もう一度お試しください。"
                                    .into()
                        }
                    }
                }
            }
            if ui.button("配線に戻る").clicked() {
                s.editing = None;
                s.message.clear();
                return;
            }
            if *src != *saved && ui.button("元の式に戻す").clicked() {
                src.clone_from(saved)
            }
            match result {
                Ok(v) => {
                    ui.label(format!("入力 {input:.3} → {v:.3}"));
                }
                Err(e) => {
                    ui.colored_label(
                        ui.visuals().error_fg_color,
                        format!("{e}。絵はそのままです。下書きはこの画面に残ります。"),
                    );
                }
            }
        });
    });
    if s.editing.is_none() && *src == *saved {
        s.drafts.remove(&id);
    }
    true
}

#[test]
fn switch_keeps_the_work_in_progress() {
    let mut s = State::default();
    let id = KeyId(K::Node, 5);
    s.selected.insert(id);
    s.pan = vec2(33., -45.);
    s.zoom = 0.7;
    s.editing = Some(id);
    for k in 1..4 {
        s.switch(k);
        assert!(s.selected.is_empty());
        assert_eq!(s.pan, Vec2::ZERO);
    }
    s.switch(0);
    assert_eq!(s.selected, Set::from([id]));
    assert_eq!(s.pan, vec2(33., -45.));
    assert_eq!(s.zoom, 0.7);
    assert_eq!(s.editing, Some(id));
}
