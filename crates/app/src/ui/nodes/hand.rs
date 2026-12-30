use super::*;
use render::hand;
type Trial = std::thread::JoinHandle<std::io::Result<ColorImage>>;
#[derive(Default)]
pub(super) struct Draft {
    selected: usize,
    examples: [Example; 3],
    shelf: Option<Example>,
}
#[derive(Default)]
struct Example {
    source: Option<String>,
    task: Option<Trial>,
    picture: Option<TextureHandle>,
    trial_frame: Option<(u64, Obj, theo_core::Time, f32)>,
    error: String,
    changed: bool,
    name: String,
    saved: Option<String>,
    pending: Option<f64>,
}
const EXAMPLES: [(&str, &str); 3] = [
    ("ぼかし", hand::BLUR),
    ("材質", hand::MATERIAL),
    ("透ける文字", hand::GLASS),
];
impl Draft {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        f: &theo_core::Frame,
        id: KeyId,
        input: f32,
    ) {
        ui.collapsing("今の絵で HLSL を試す", |ui| {
            ui.label(format!("入力 x = {input:.3}"));
            ui.horizontal_wrapped(|ui| {
                for (i, (name, _)) in EXAMPLES.iter().enumerate() {
                    ui.choose(&mut self.selected, i, *name);
                }
                if self.shelf.is_some() {
                    ui.choose(&mut self.selected, 3, "残した式");
                }
                ui.menu_button("式を開く", |ui| {
                    use theo_core::storage::clips::calculations::Library;
                    let entries = Library::open().and_then(|lib| {
                        let mut entries = vec![];
                        for key in lib.keys()? {
                            let Ok(group) = key.and_then(|key| lib.read(&key)) else {
                                continue;
                            };
                            if group.function().is_some() {
                                entries.push(group);
                            }
                        }
                        entries.sort_by(|a, b| a.name.cmp(&b.name));
                        Ok(entries)
                    });
                    match entries {
                        Ok(entries) => {
                            for group in entries {
                                if ui.button(&group.name).clicked()
                                    && let Some((source, _)) = group.function()
                                {
                                    self.shelf = Some(Example {
                                        source: Some(source.into()),
                                        name: group.name.clone(),
                                        pending: Some(0.),
                                        changed: true,
                                        ..Default::default()
                                    });
                                    self.selected = 3;
                                    ui.close();
                                }
                            }
                        }
                        Err(e) => {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                    }
                });
            });
            let i = self.selected;
            let editor = Id::unique(("nodes.hand", &f.project, id, i));
            if let Some((_, initial)) = EXAMPLES.get(i) {
                self.examples[i].show(ui, p, f, input, editor, initial);
            } else if let Some(example) = &mut self.shelf {
                example.show(ui, p, f, input, editor, "");
            }
        });
    }
}
impl Example {
    fn accept(
        &mut self,
        ctx: &eframe::egui::Context,
        result: std::thread::Result<std::io::Result<ColorImage>>,
    ) {
        if !self.changed {
            match result {
                Ok(Ok(image)) => {
                    self.picture = Some(ctx.load_texture("HLSL", image, Default::default()));
                    self.error.clear();
                }
                Ok(Err(e)) => self.error = diagnostic(&e.to_string()),
                Err(_) => self.error = "試し描きに失敗しました。".into(),
            }
        }
    }

    fn matches_trial(&self, stamp: u64, stage: Obj, time: theo_core::Time, input: f32) -> bool {
        self.trial_frame.is_some_and(|(saved, scene, at, x)| {
            saved == stamp && scene == stage && at.compare(time).is_eq() && x == input
        })
    }

    fn text(&mut self, initial: &str) -> &mut String {
        self.source.get_or_insert_with(|| initial.into())
    }
    fn show(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        f: &theo_core::Frame,
        input: f32,
        editor: Id,
        initial: &str,
    ) {
        let field = ui.add(
            TextEdit::multiline(self.text(initial))
                .id(editor)
                .code_editor()
                .desired_rows(9)
                .desired_width(f32::INFINITY),
        );
        ui.ctx()
            .accesskit_node_builder(field.id, |n| n.set_label("HLSLの式"));
        if field.changed() {
            self.changed = true;
            self.saved = None;
            self.pending = Some(ui.input(|i| i.time) + 0.3);
            self.error.clear();
        }
        if self.task.as_ref().is_some_and(|t| t.is_finished()) {
            let result = self.task.take().unwrap().join();
            self.accept(ui.ctx(), result);
        }
        let due = self.pending.is_some_and(|at| ui.input(|i| i.time >= at));
        if self.pending.is_some() && !due {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        if self.task.is_some() {
            ui.label("試し描き中…");
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        } else if ui.button("この関数で試し描き").clicked() || due {
            self.pending = None;
            let project = p.clone();
            let stage = f.stage;
            let time = f.time;
            let source = self.text(initial).clone();
            self.error.clear();
            match std::thread::Builder::new().spawn(move || {
                let size = project.size();
                let image = render::Renderer::new()?.frame_at(&project, stage, time)?;
                let out = hand::preview(
                    &source,
                    hand::Picture {
                        size,
                        image: &image,
                        background: &image,
                        depth: &vec![0.5; image.len() / 4],
                        input,
                        seconds: time.seconds() as f32,
                    },
                )?;
                Ok(ColorImage::from_rgba_unmultiplied(
                    [size.0 as usize, size.1 as usize],
                    &out,
                ))
            }) {
                Ok(t) => {
                    self.changed = false;
                    self.trial_frame = Some((f.render_stamp(), stage, time, input));
                    self.task = Some(t);
                    ui.ctx().request_repaint();
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().error_fg_color, self.error.as_str());
        }
        ui.horizontal_wrapped(|ui| {
            use theo_core::storage::clips::calculations::{Group, Library};
            let name = ui.add(
                TextEdit::singleline(&mut self.name)
                    .hint_text("式の名前")
                    .char_limit(80)
                    .desired_width(120.),
            );
            ui.ctx()
                .accesskit_node_builder(name.id, |n| n.set_label("式の名前"));
            if name.changed() {
                self.saved = None;
            }
            let ready = self.picture.is_some()
                && !self.changed
                && self.task.is_none()
                && self.error.is_empty()
                && !self.name.trim().is_empty()
                && self.saved.is_none();
            if ui
                .add_enabled(
                    ready,
                    eframe::egui::Button::new(if self.saved.is_some() {
                        "棚に保存済み"
                    } else {
                        "棚に入れる"
                    }),
                )
                .clicked()
            {
                let source = self.text(initial).clone();
                match Group::paint(self.name.trim().into(), source, input.into())
                    .and_then(|g| Library::open()?.save(&g))
                {
                    Ok(key) => {
                        self.saved = Some(key);
                        super::super::calculations::invalidate();
                    }
                    Err(e) => self.error = e,
                }
            }
        });
        if let Some(t) = &self.picture {
            if self.changed
                || self.task.is_some()
                || !self.error.is_empty()
                || !self.matches_trial(f.render_stamp(), f.stage, f.time, input)
            {
                ui.label("前の試し描き");
            }
            let size = t.resolution_vec2();
            ui.image((t.id(), size * (ui.available_width() / size.x).min(1.0)));
        }
    }
}
fn diagnostic(message: &str) -> String {
    if let Some(line) = message
        .split("paint.hlsl:")
        .nth(1)
        .and_then(|s| s.split(':').next())
        .and_then(|s| s.parse::<usize>().ok())
    {
        format!("{line}行目。名前、型、括弧を確認してください。")
    } else {
        message.to_owned()
    }
}
#[cfg(test)]
pub(in crate::ui) fn save_by_typing(source: &str) -> String {
    use eframe::egui::{Event, Modifiers, accesskit::Role};
    use egui_kittest::{Harness, kittest::Queryable};
    let project = Project::new("白紙".into(), 128, 96).unwrap();
    let mut cache = theo_core::Cache::default();
    let mut h = Harness::builder()
        .with_size(vec2(640., 540.))
        .with_context_setup(crate::ui::style)
        .build_ui_state(
            move |ui, draft: &mut Example| {
                let frame =
                    theo_core::evaluate(&project, project.selected_stage(), 0.0.into(), &mut cache)
                        .unwrap();

                draft.show(
                    ui,
                    &project,
                    frame,
                    0.25,
                    Id::unique("write-paint"),
                    hand::MATERIAL,
                );
            },
            Example::default(),
        );
    // 書く、間違える、直すの順に進める。間違えた間も、前に描けた絵を見ていられる。
    let mut last = None;
    for (code, good) in [
        (source, true),
        ("float4 paint(float2 uv) {\n return missing;\n}", false),
        (source, true),
    ] {
        h.get_by_role(Role::MultilineTextInput).click();
        h.step();
        h.key_press_modifiers(Modifiers::COMMAND, Key::A);
        h.step();
        h.event(Event::Paste(code.into()));
        h.step();
        let start = std::time::Instant::now();
        while h.state().changed || h.state().task.is_some() || h.state().pending.is_some() {
            assert!(start.elapsed() < std::time::Duration::from_secs(20));
            h.step();
        }
        h.step();
        let now = h.state().picture.as_ref().map(TextureHandle::id);
        if good {
            assert!(h.state().error.is_empty(), "{}", h.state().error);
            assert!(now.is_some() && now != last);
            assert!(h.query_by_label("前の試し描き").is_none());
        } else {
            h.get_by_label_contains("2行目。");
            h.get_by_label("前の試し描き");
            assert_eq!(now, last);
        }
        last = now;
    }
    h.get_by_role(Role::TextInput).click();
    h.step();
    h.event(Event::Text("三色".into()));
    let start = std::time::Instant::now();
    while h.state().picture.is_none() || h.state().name.is_empty() {
        assert!(h.state().error.is_empty(), "{}", h.state().error);
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
        h.step();
    }
    h.get_by_label("棚に入れる").click();
    while h.state().saved.is_none() {
        assert!(h.state().error.is_empty(), "{}", h.state().error);
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
        h.step();
    }
    h.state().saved.clone().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bad_edit_shows_the_line_and_keeps_the_previous_picture() {
        let ctx = eframe::egui::Context::default();
        let image = ColorImage::from_rgba_unmultiplied([1, 1], &[12, 34, 56, 255]);
        let texture = ctx.load_texture("前の絵", image, Default::default());
        let id = texture.id();
        let mut example = Example {
            picture: Some(texture),
            ..Default::default()
        };
        example.accept(
            &ctx,
            Ok(Err(std::io::Error::other("paint.hlsl:3:8: error"))),
        );
        assert!(example.error.contains("3行目"));
        assert_eq!(example.picture.unwrap().id(), id);
    }
    #[test]
    fn trial_depends_on_scene_time_and_input() {
        let scene = theo_core::FIRST;
        let other = Obj(scene.0, scene.1 + 1);
        let example = Example {
            trial_frame: Some((7, scene, 0.5.into(), 1.)),
            ..Default::default()
        };
        assert!(example.matches_trial(7, scene, 0.5.into(), 1.));
        assert!(!example.matches_trial(8, scene, 0.5.into(), 1.));
        assert!(!example.matches_trial(7, other, 0.5.into(), 1.));
        assert!(!example.matches_trial(7, scene, 0.6.into(), 1.));
        assert!(!example.matches_trial(7, scene, 0.5.into(), 2.));
    }

    #[test]
    fn switching_examples_keeps_edits_and_blank_text() {
        let mut draft = Draft::default();
        draft.examples[0].text(hand::BLUR).clear();
        draft.examples[1].text(hand::MATERIAL).push_str("// test");
        assert_eq!(draft.examples[2].text(hand::GLASS).as_str(), hand::GLASS);
        assert!(draft.examples[0].text(hand::BLUR).is_empty());
        assert!(draft.examples[1].text(hand::MATERIAL).ends_with("// test"));
    }
}
