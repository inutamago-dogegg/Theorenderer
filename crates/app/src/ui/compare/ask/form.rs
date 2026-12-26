use super::*;

type Shot = (Vec<u8>, ColorImage);
#[derive(Default)]
pub(super) struct Preview {
    key: Option<(u64, Object, f64, BTreeSet<Object>)>,
    loading: Option<Receiver<Option<Shot>>>,
    ready: Option<(Vec<u8>, TextureHandle)>,
    attach: bool,
}
fn render_shot(p: &Project) -> Option<Shot> {
    let bytes = render::png(p, p.workspace.time).ok()?;
    let mut reader = png::Decoder::new(std::io::Cursor::new(&bytes))
        .read_info()
        .ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let im = ColorImage::from_rgba_unmultiplied([info.width as usize, info.height as usize], &buf);
    Some((bytes, im))
}
impl Preview {
    fn show(
        &mut self,
        ui: &mut Ui,
        p: &Project,
        rev: u64,
        allowed: bool,
        scope: &BTreeSet<Object>,
    ) {
        let key = (rev, p.selected_stage(), p.workspace.time, scope.clone());
        if self.key.as_ref() != Some(&key) || !allowed {
            *self = Self::default();
        }
        if !allowed {
            ui.weak("外した内容が写る可能性があるので、文だけ送ります。");
            return;
        }
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    return;
                }
                result => {
                    self.loading = None;
                    self.ready = result.ok().flatten().map(|(png, im)| {
                        (
                            png,
                            ui.ctx().load_texture("送る絵", im, TextureOptions::LINEAR),
                        )
                    });
                }
            }
        }
        if let Some((_, texture)) = &self.ready {
            ui.add(
                Image::new(texture)
                    .max_width(ui.available_width())
                    .max_height(200.),
            );
            ui.checkbox(&mut self.attach, "選んだ物の周りも含め、この絵を送る");
        } else {
            if self.key.is_some() {
                ui.label("絵を作れませんでした。文だけでも頼めます。");
            }
            if ui.button("今の絵を確認する").clicked() {
                let (tx, rx) = mpsc::channel();
                self.key = Some(key);
                self.loading = Some(rx);
                let p = p.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(render_shot(&p));
                });
            }
        }
    }
}
#[cfg(not(test))]
fn executable() -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(if cfg!(windows) { "codex.exe" } else { "codex" }))
        .find(|p| p.is_file())
}
impl Ask {
    fn provider(&mut self) -> Option<Box<dyn Provider + Send>> {
        #[cfg(test)]
        {
            self.fake.take()
        }
        #[cfg(not(test))]
        Some(Box::new(ai::Codex {
            executable: executable()?,
            conversation: match self.mode {
                1 => ai::Conversation::New,
                2 => ai::Conversation::Resume(self.thread.clone()?),
                _ => ai::Conversation::Once,
            },
            model: None,
            effort: None,
        }))
    }
    pub(super) fn form(&mut self, d: &mut Doc, ui: &mut Ui) {
        ui.set_width(ui.available_width().max(220.));
        if self.job.is_some() {
            ui.horizontal_wrapped(|ui| self.progress(ui));
            ui.strong("頼んだこと");
            ui.label(&self.words);
            if !self.answer.is_empty() {
                ui.strong("届いた返事");
                ui.label(&self.answer);
            }
            return;
        }
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        if let Some(id) = self.report.variant
            && d.editor.project().variant(id).is_ok()
            && ui.button("本編と並べる").clicked()
        {
            d.state.compare.active = Some(id);
            d.state.compare.pictures.side_by_side();
            d.cancel_mark();
            d.state.screen = Some("compare");
            self.open = false;
        }
        for (n, why) in &self.report.rejected {
            ui.label(format!("{}番目は使えません。{why}", n + 1));
        }
        for code in &self.report.review {
            ui.group(|ui| {
                ui.label(format!(
                    "{} のコード（未使用）",
                    name(d.editor.project(), code.target)
                ));
                ui.monospace(&code.code);
                if ui.button("コードをコピー").clicked() {
                    ui.ctx().copy_text(code.code.clone());
                }
            });
        }
        if !self.report.conflicts.is_empty() {
            self.conflicts(d, ui);
            if self.pending.is_some() && ui.button("本編を変えずに依頼に戻る").clicked()
            {
                self.pending = None;
                self.report = Default::default();
                self.message.clear();
            }
            return;
        }
        if self.pending.is_some() {
            ui.label("返事を貼り付ける");
            ui.add(
                TextEdit::multiline(&mut self.answer)
                    .desired_width(f32::INFINITY)
                    .desired_rows(4),
            );
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        !self.answer.trim().is_empty(),
                        Button::new("返事を案にする"),
                    )
                    .clicked()
                    && self.save_paste()
                {
                    self.review(d);
                }
                if ui.button("依頼に戻る").clicked() {
                    self.pending = None;
                    self.message.clear();
                }
            });
            return;
        }
        if let Some((sent, path)) = &self.saved
            && ui.button("保存した返事を案にする").clicked()
        {
            if let Some(request) = sent.request(d.editor.project()) {
                self.pending = Some(Pending {
                    request: Arc::new(request),
                    automatic: false,
                    archive: path.clone(),
                });
                self.saved = None;
                self.review(d);
            } else {
                self.message="頼んだときと舞台か内容が違います。返事は残っています。今の絵でもう一度頼んでください。".into();
            }
            return;
        }
        if !self.history.is_empty() {
            ui.collapsing("保存した返事", |ui| {
                for (i, path) in self.history.clone().iter().enumerate().rev() {
                    if ui
                        .button(format!("{}回目　{}", i + 1, stamp(path)))
                        .clicked()
                    {
                        self.restore(path);
                    }
                }
                ui.label(&self.answer);
            });
        }
        ui.separator();
        let p = d.editor.project();
        let selection: BTreeSet<_> = d.selection().into_iter().collect();
        let names = selection
            .iter()
            .map(|&id| name(p, id))
            .collect::<Vec<_>>()
            .join("と");
        let target = if self.whole {
            "舞台全体"
        } else if names.is_empty() {
            "選んだ物"
        } else {
            &names
        };
        ui.strong(target);
        let label = ui.label(if self.thread.is_some() && self.mode == 2 {
            "もう少しどうしたい？"
        } else {
            "どう変えてみたい？"
        });
        ui.add(
            TextEdit::multiline(&mut self.words)
                .hint_text(format!("例　{target}を夕方の光に合わせて"))
                .desired_rows(2)
                .desired_width(f32::INFINITY),
        )
        .labelled_by(label.id);
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.whole, false, "選んだ所");
            ui.radio_value(&mut self.whole, true, "舞台全体");
        });
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.automatic, false, "確かめてから採る");
            ui.radio_value(&mut self.automatic, true, "自動で本編に採る");
        });
        if !self.whole
            && (selection.is_empty() || (d.screen_id() == "scene" && d.state.selection.is_empty()))
        {
            ui.label("変えたい物を選んでください。");
            return;
        }
        let scope = if self.whole {
            BTreeSet::new()
        } else {
            selection
        };
        let fixed = p.fixed();
        let grant = Grant {
            origin: Origin::Ai,
            scope: None,
            fixed: fixed.clone(),
            direct: self.automatic,
        };
        let Ok(mut draft) =
            ai::Draft::new(p, p.selected_stage(), &scope, grant, self.words.clone())
        else {
            ui.label("この舞台で変えたい物を選び直してください。");
            return;
        };
        if !fixed.is_empty() {
            ui.label(format!(
                "固定中　{}",
                fixed
                    .iter()
                    .map(|&id| name(p, id))
                    .collect::<Vec<_>>()
                    .join("、")
            ));
        }
        ui.collapsing("送るものを選ぶ", |ui| {
            for &id in &draft.included {
                ui.push_id(id, |ui| {
                    let mut include = !self.omitted.contains(&id);
                    if ui.checkbox(&mut include, name(p, id)).changed() {
                        if include {
                            self.omitted.remove(&id);
                        } else {
                            self.omitted.insert(id);
                        }
                    }
                    if include {
                        ui.collapsing("送る内容を選ぶ", |ui| {
                            for f in fields::fields_for(id.0) {
                                let a = id.at(f.name);
                                if f.name == "source" {
                                    continue;
                                }
                                let Ok(v) = p.read_value(&a) else { continue };
                                let mut on = !self.hidden.contains(&a);
                                if ui
                                    .checkbox(
                                        &mut on,
                                        format!(
                                            "{}　{}",
                                            f.label,
                                            describe(serde_json::to_value(v).ok().as_ref(), &a)
                                        ),
                                    )
                                    .changed()
                                {
                                    if on {
                                        self.hidden.remove(&a);
                                    } else {
                                        self.hidden.insert(a);
                                    }
                                }
                            }
                        });
                    }
                });
            }
        });
        if (!self.omitted.is_empty() || !self.hidden.is_empty())
            && ui.button("外した項目をすべて戻す").clicked()
        {
            self.omitted.clear();
            self.hidden.clear();
        }
        self.picture.show(
            ui,
            p,
            d.revision,
            self.omitted.is_empty() && self.hidden.is_empty(),
            &scope,
        );
        draft.included.retain(|id| !self.omitted.contains(id));
        if draft.included.is_empty() {
            ui.label("送る物を一つ以上選んでください。");
            return;
        }
        draft.excluded_fields = self
            .hidden
            .iter()
            .filter(|a| draft.included.contains(&a.0))
            .cloned()
            .collect();
        if self.picture.attach
            && let Some((png, _)) = &self.picture.ready
        {
            draft.pictures.push(ai::Picture {
                png: png.clone(),
                depicts: draft.included.clone(),
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut self.mode, 0, "今回だけ");
            ui.radio_value(&mut self.mode, 1, "新しい会話");
            if self.thread.is_some() {
                ui.radio_value(&mut self.mode, 2, "前の続き");
            }
        });
        if self.mode == 2 {
            ui.weak("前の会話で送った内容も使います。");
        }
        if self.words.trim().is_empty() {
            ui.add_enabled(false, Button::new("Codex に頼む"));
            ui.add_enabled(false, Button::new("普段の会話に渡す文をコピー"));
            return;
        }
        let request = match draft.prepare() {
            Ok(r) => r,
            Err(e) => {
                ui.label(e);
                return;
            }
        };
        ui.collapsing("送る文を読む", |ui| {
            ui.label(request.prompt());
        });
        if primary(ui, "Codex に頼む").clicked() {
            if let Some(provider) = self.provider() {
                if self.begin(request, p.selected_stage()) {
                    self.send(provider);
                }
            } else {
                self.message = ai::Failure::Missing.message().into();
            }
        } else if ui.button("普段の会話に渡す文をコピー").clicked() {
            let prompt = request.prompt().to_owned();
            if !self.begin(request, p.selected_stage()) {
                return;
            }
            ui.ctx().copy_text(prompt);
            self.pending.as_mut().unwrap().automatic = false;
            self.message = "文をコピーしました。絵は含みません。".into();
        }
    }
    fn conflicts(&mut self, d: &mut Doc, ui: &mut Ui) {
        if self.reviewed != d.revision {
            self.review(d);
            return;
        }
        for c in &self.report.conflicts {
            let a = &c.address;
            let value = |v: &Value| describe(serde_json::to_value(v).ok().as_ref(), a);
            ui.group(|ui| {
                ui.strong(format!(
                    "{}　{}",
                    name(d.editor.project(), a.0),
                    fields::lookup(a).map_or("変更", |f| f.label)
                ));
                if let Some(t) = c.time {
                    ui.label(format!("{:.2} 秒", t.seconds()));
                }
                let choice = self.choices.get(&c.index);
                let mine = matches!(choice, Some(ai::Choice::Mine));
                let theirs = matches!(choice, Some(ai::Choice::Theirs));
                if ui
                    .selectable_label(
                        mine,
                        format!(
                            "手直し　{}",
                            c.current.as_ref().map_or("なし".into(), value)
                        ),
                    )
                    .clicked()
                {
                    self.choices.insert(c.index, ai::Choice::Mine);
                }
                if ui
                    .selectable_label(theirs, format!("案　{}", value(&c.proposed)))
                    .clicked()
                {
                    self.choices.insert(c.index, ai::Choice::Theirs);
                }
            });
        }
        if ui
            .add_enabled(
                self.report
                    .conflicts
                    .iter()
                    .all(|c| self.choices.contains_key(&c.index)),
                Button::new("選んだ内容で進む"),
            )
            .clicked()
        {
            self.review(d);
        }
    }
}
