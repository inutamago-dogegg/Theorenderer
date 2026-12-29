use super::*;
use doc::Tab;
use theocore::keys::{self, Error, Platform, Replace};
#[derive(Clone, Copy)]
enum Action {
    New,
    Open,
    Home,
    Title,
    Card(usize, &'static str),
    Bound(usize, Option<Pos2>),
    Restore,
    Past,
    Ask,
    Outside,
    Disconnect,
    Reattach,
    Pin,
    Folder,
    CopyProject,
    DuplicateProject,
    Cleanup,
    Layer(drawing::LayerAction),
    Menu(&'static str),
    Light,
    Vector,
    Color,
    Lock,
    RenameLayer,
    View(bool),
    Drive(theo_core::Id, &'static str),
    Wave(theo_core::Id, Option<theo_core::Id>),
    Screen(&'static str),
    Export,
    PlacePhoto,
    CopyLayer,
    Compare,
    Solo,
    Fit,
    Reset,
    Pane(&'static Tab),
    Add,
    ObjectMenu,
    ObjectSection(&'static str),
    Spark(usize),
    Delete,
    Toggle,
    Move(bool),
    AddMotion(theo_core::Id, &'static str),
    Freeze(theo_core::Id),
}
impl Studio {
    fn key_button(&mut self, ui: &mut Ui, id: &str, idx: usize, f2: bool) {
        let ctx = ui.ctx().clone();
        if f2 {
            self.bindings.listen(id.into());
        }
        let Some(edit) = self.bindings.edit.as_ref().filter(|e| e.id == id) else {
            let key = bindings::label(&ctx, id);
            if ui
                .button(if key.is_empty() {
                    "キーを割り当てる"
                } else {
                    key.as_str()
                })
                .clicked()
            {
                self.choice = idx;
                self.bindings.listen(id.into());
            }
            return;
        };
        let changed = self.bindings.rows().iter().any(|r| r.id == id && r.changed);
        let mut take = None;
        let mut reset = false;
        ui.with_layout(Layout::top_down(Align::Max), |ui| {
            ui.set_max_width(ui.available_width().min(220.));
            match &edit.error {
                Some(Error::Taken { key, by }) => {
                    let name = self.bindings.rows().iter().find(|r| r.id == *by).unwrap();
                    ui.label(format!(
                        "{}　「{}」",
                        key.label(Platform::current()),
                        name.name
                    ));
                    if ui.button("置き換える").clicked() {
                        take = Some(key.clone());
                    }
                }
                Some(Error::Busy | Error::Newer | Error::Write) => {
                    ui.label("キーを保存できません");
                }
                Some(_) => {
                    ui.label("使えないキーです");
                }
                None => {
                    ui.label("キーを入力");
                }
            }
            if keys::common(id).is_some() {
                ui.small("全ツール");
            }
            if changed {
                reset = ui.button("初めのキーに戻す").clicked();
            }
        });
        if reset || take.is_some() {
            self.bindings.change(&ctx, take, Replace::Take);
        }
    }

    pub(super) fn commands(&mut self, ui: &mut Ui) {
        use Action::*;
        let ctx = ui.ctx().clone();
        ui.heading("操作を検索")
            .on_hover_text(bindings::label(&ctx, "commands"));
        let (up, down, enter, f2) = ctx.input_mut(|i| {
            let mut key = |key| i.consume_key(Modifiers::NONE, key);
            (
                key(Key::ArrowUp),
                key(Key::ArrowDown),
                key(Key::Enter),
                key(Key::F2),
            )
        });
        let hint = "操作名やキーで検索（例　保存）";
        let r = ui.add(
            TextEdit::singleline(&mut self.command)
                .align(Align2::LEFT_CENTER)
                .hint_text(hint)
                .desired_width((ui.available_width() - 10.).max(1.)),
        );
        ctx.accesskit_node_builder(r.id, |n| n.set_label(hint));
        if self.focus || r.changed() {
            self.choice = 0;
            self.bindings.edit = None;
            self.bindings.pinned = None;
        }
        if self.bindings.waiting() {
            // 文字欄に置いたままだと、日本語入力が押したキーを先に受け取る。
            r.surrender_focus();
        } else if self.focus || up || down || enter || ctx.memory(|m| m.focused().is_none()) {
            r.request_focus();
            self.focus = false;
        }
        let query = self.command.trim().to_lowercase();
        let additions = match &mut self.doc {
            Some(d) if !query.is_empty() && d.state.motion.open => motion::additions(d),
            _ => Vec::new(),
        };
        let mut list = Vec::new();
        let mut add = |act: Action, name: &str, key: &str, aliases: &str| {
            let id = match act {
                New => Some("new"),
                Solo => Some("solo"),
                Fit => Some("fit"),
                Bound(i, _) => Some(self.bindings.rows()[i].id.as_str()),
                _ => None,
            };
            if format!("{name} {key} {aliases}")
                .to_lowercase()
                .contains(&query)
                || id.is_some() && id == self.bindings.pinned.as_deref()
            {
                let enabled = match (act, id, &self.doc) {
                    (Restore, _, Some(d)) => !d.waiting(),
                    (_, Some("undo"), Some(d)) => d.can_undo(),
                    (_, Some("redo"), Some(d)) => d.editor.can_redo(),
                    _ => true,
                };
                list.push((
                    act,
                    name.to_owned(),
                    key.to_owned(),
                    id.map(str::to_owned),
                    enabled,
                ));
            }
        };
        add(
            New,
            "新しい作品",
            &bindings::label(&ctx, "new"),
            "新規 作成 作品を新しく作る new",
        );
        add(Open, "作品フォルダを開く", "", "作品を開く open");
        if self.doc.is_none() && !query.is_empty() {
            for (i, r) in self.recent.iter().enumerate() {
                if self.gallery.busy(&r.path).is_some() {
                    continue;
                }
                for &item in gallery::actions(r.missing(&["project.json"])) {
                    add(
                        Card(i, item),
                        &format!("{}　「{}」", item, r.name),
                        "",
                        if item == "複製" {
                            "写す コピー"
                        } else {
                            ""
                        },
                    );
                }
            }
        }
        for (id, field, label) in additions {
            add(
                AddMotion(id, field),
                &format!("{label}にキーを追加"),
                "",
                "動きを追加",
            );
        }
        if !query.is_empty()
            && let Some(d) = &self.doc
        {
            for (id, label) in motion::fixed::targets(d.editor.project()) {
                add(Freeze(id), &format!("固定　{label}"), "", "動きを固定");
            }
        }
        if let Some(d) = &self.doc {
            add(
                Export,
                "書き出す",
                "",
                "書き出し 保存先 PNG MP4 動画 連番 静止画",
            );
            add(Title, "作品名を変更", "", "名前を変える 改名 rename");
            add(
                Outside,
                "いつものAIソフトをつなぐ",
                "",
                "外部からの操作 接続 CLI MCP",
            );
            if d.outside.connected() {
                add(Disconnect, "外のAIとの接続を切る", "", "切断 接続を切る");
            }
            add(Folder, "フォルダを表示", "", "場所");
            add(CopyProject, "別の場所にコピーを保存", "", "別名");
            if !d.waiting() {
                add(DuplicateProject, "作品を複製", "", "コピー");
                if !d.saving() && d.jobs.is_empty() {
                    add(
                        CopyProject,
                        "素材ごとコピー",
                        "",
                        "素材ごと別の場所にコピー",
                    );
                    add(Cleanup, "使っていない素材を片付ける", "", "退避 素材の整理");
                }
            }
            if matches!(d.screen_id(), "canvas" | "scene") {
                add(
                    Menu("layer-types"),
                    "新しい層の種類",
                    "",
                    "追加 ドット絵 文字を重ねる このコマだけ描く 立体に描く 目印を置く 錆を描く 番号を描く",
                );
                if d.can_reattach() {
                    add(Reattach, "付け直す", "", "立体に描いた絵");
                }
                add(
                    Menu("layer-more"),
                    "選んだレイヤーの操作",
                    "",
                    "一緒に直す複製 切り離す このレイヤーの案を頼む",
                );
                add(
                    Menu("scene-add"),
                    "立体を追加",
                    "",
                    "3D 球 箱 平面 円柱 円錐 輪 光 カメラ GLB",
                );
                add(Light, "光を重ねる（加算）", "", "新しい層 光だけ");
                add(Vector, "線や形を描く層を追加", "", "ベクター");
                add(Color, "色を選ぶ", "", "色相環 色番号 パレット");
                if d.screen_id() == "scene" {
                    let side = d.state.scene.side;
                    add(
                        View(!side),
                        if side { "完成画面" } else { "シーン" },
                        "",
                        "表示 3D",
                    );
                }
                for action in [
                    drawing::LayerAction::Folder,
                    drawing::LayerAction::Clip,
                    drawing::LayerAction::Mask,
                ] {
                    if d.layer_enabled(action) {
                        add(Layer(action), d.layer_action_name(action), "", "レイヤー");
                    }
                }
                let layer = &d.editor.project().layers()[d.selected_index()];
                add(RenameLayer, "レイヤー名を変更", "", "層の名前を変える");
                add(
                    Lock,
                    if layer.fixed {
                        "レイヤーの固定を解除"
                    } else {
                        "レイヤーを固定"
                    },
                    "",
                    "鍵 ロック",
                );
                if matches!(
                    layer.content,
                    theo_core::Content::Raster
                        | theo_core::Content::Vector(_)
                        | theo_core::Content::Folder
                ) {
                    add(
                        Menu("layer-mix"),
                        "重ね方・組",
                        "",
                        "通常 乗算 スクリーン オーバーレイ 加算 下の層と組にする 組から外す 組を解く 透明部分を保護 フォルダに入れる",
                    );
                }
                add(
                    Drive(layer.uid(), "opacity"),
                    "レイヤーの不透明度を計算で動かす",
                    "",
                    "計算を見る",
                );
                if let [id] = scene::selected(d).as_slice() {
                    for field in theo_core::fields::fields_for(id.0).filter(|f| f.wire) {
                        add(
                            Drive(*id, field.name),
                            &format!("{}を計算で動かす", field.label),
                            "",
                            "計算を見る",
                        );
                    }
                    if id.0 == theo_core::Kind::Object {
                        let (name, wire) = nodes::wave_action(d, *id);
                        add(Wave(*id, wire), name, "", "高さ 波");
                    }
                }
                add(Ask, "AIに頼む", "", "依頼 Codex");
            }
            for &(id, _, name) in &REG.screens {
                if !matches!(id, "scene" | "past")
                    && d.screen_id() != id
                    && !self.bindings.rows().iter().any(|r| r.id == id)
                {
                    let words = if id == "nodes" {
                        "画面 並べ方 一つだけ直す 形 列 間隔 曲線 格子 円"
                    } else {
                        "画面"
                    };
                    add(Screen(id), name, "", words);
                }
            }
            add(PlacePhoto, "画像を配置", "", "写真 PSD PSB");
            add(Past, "前の形", "", "履歴 戻す");
            if d.screen_id() == "compare"
                && let Some(id) = d.state.compare.current(d.editor.project())
            {
                add(
                    Pin,
                    if compare::pinned(d.editor.project(), id) {
                        "印を外す"
                    } else {
                        "印を付ける"
                    },
                    "",
                    "案の印",
                );
            }
            add(Compare, "案を比べる", "", "見比べ 変えた所");
            let mut scopes = d.scopes(&ctx);
            // 検索結果にマウスを移しても、開いた場所の操作を選ぶ。
            scopes.retain(|&scope| scope != "graph");
            let graph = self.graph_commands.is_some();
            if graph {
                scopes.insert(0, "graph");
            }
            for (index, row) in self.bindings.rows().iter().enumerate() {
                let id = row.id.as_str();
                if id == "compare.discard" && d.state.compare.current(d.editor.project()).is_none()
                    || matches!(id, "compare.menu" | "compare.overlay")
                        && !d.state.compare.has_variant()
                    || matches!(id, "new" | "commands" | "solo" | "fit")
                    || id == "paste" && !graph && !scopes.contains(&"clipboard")
                    || graph && !id.starts_with("compare.") && !d.state.nodes.available(id)
                    || !graph
                        && (id == "duplicate" || id == "delete" && !scopes.contains(&"points"))
                        && scene::selected(d).is_empty()
                {
                    continue;
                }
                let active = row.scopes.is_empty()
                    || row.scopes.iter().any(|s| scopes.contains(&s.as_str()));
                let tool = REG.tools.iter().any(|t| t.id == id);
                if !active && !tool {
                    continue;
                }
                let key = if active {
                    self.bindings.active_label(id, &scopes)
                } else {
                    String::new()
                };
                let words = format!(
                    "{id} {} {}",
                    row.words.join(" "),
                    match id {
                        "compare.discard" => "案を削除",
                        "compare.menu" => "捨てる 先頭に固定 写しを作る 案の名前を変更",
                        "references.add" => "画像・動画・曲を選ぶ",
                        "undo" => "取消 戻る",
                        "redo" => "やり直し",
                        _ => "",
                    }
                );
                let name = match id {
                    "delete" if graph => "選んだ計算や線を削除",
                    "delete" if scopes.contains(&"points") => "選んだ時間のキーを削除",
                    "delete" => "選んだ立体を削除",
                    "duplicate" if graph => "選んだ計算を複製",
                    "duplicate" => "選んだ立体を複製",
                    _ => &row.name,
                };
                add(Bound(index, self.graph_commands), name, &key, &words);
            }
            if d.dirty {
                add(Restore, &d.restore_label(), "", "保存した時点に戻す 復元");
            }
            let i = d.selected_index();
            let layers = d.editor.project().layers();
            let l = &layers[i];
            let name = &l.name;
            if matches!(
                l.content,
                theo_core::Content::Raster | theo_core::Content::Vector(_)
            ) {
                add(CopyLayer, "選んだレイヤーを複製", "", "層 コピー");
            }
            add(
                Add,
                "レイヤーを追加",
                "",
                "新規 新しい層 筆で描く layer add",
            );
            if d.screen_id() == "scene" && !scene::selected(d).is_empty() {
                add(
                    ObjectMenu,
                    "物を追加",
                    "",
                    "立体 3D 球 箱 平面 円柱 円錐 輪",
                );
            }
            if !d.state.selection.is_empty()
                && d.state
                    .selection
                    .iter()
                    .all(|id| id.0 == theo_core::Kind::Object)
                && matches!(d.screen_id(), "canvas" | "scene")
            {
                for (title, words) in [
                    ("色", "明るい色 暗い色 枠の中を二色にする RGBA"),
                    ("形の細部", "細部の量"),
                    ("姿勢", "姿勢の控え"),
                    ("その他", "物の設定"),
                ] {
                    add(ObjectSection(title), title, "", words);
                }
            }
            for (index, name) in sparks::NAMES.iter().enumerate() {
                add(
                    Spark(index),
                    name,
                    "",
                    "飛沫 火花 粒 パーティクル レイヤーを追加",
                );
            }
            if layers.len() > 1 {
                add(
                    Delete,
                    &format!("『{name}』を削除"),
                    "",
                    "レイヤーを削除 delete",
                );
            }
            add(
                Toggle,
                &format!("『{name}』を{}", if l.visible { "隠す" } else { "表示" }),
                "",
                "レイヤーの表示を切り替え 非表示 visibility",
            );
            if i + 1 < layers.len() {
                add(
                    Move(true),
                    &format!("『{name}』を一つ上へ"),
                    "",
                    "レイヤーを上へ",
                );
            }
            if i > 0 {
                add(
                    Move(false),
                    &format!("『{name}』を一つ下へ"),
                    "",
                    "レイヤーを下へ",
                );
            }
            for tab in REG
                .panes
                .iter()
                .map(|p| &p.tab)
                .filter(|t| **t != Tab::Canvas)
            {
                add(Pane(tab), &tab.show_label(), "", "開く");
            }
            add(
                Solo,
                if d.solo {
                    "編集画面に戻る"
                } else {
                    "作品だけを表示"
                },
                &bindings::label(&ctx, "solo"),
                "全画面",
            );
            add(Fit, "全体を表示", &bindings::label(&ctx, "fit"), "fit");
            add(Reset, "画面配置をリセット", "", "配置を初期状態に戻す");
            add(Home, "作品一覧に戻る", "", "home");
        }
        if list.is_empty() {
            ui.label(format!("「{}」に一致する操作はありません", self.command));
            return;
        }
        self.choice = self.choice.min(list.len() - 1);
        if down {
            self.choice = (self.choice + 1) % list.len();
        }
        if up {
            self.choice = (self.choice + list.len() - 1) % list.len();
        }
        if std::mem::take(&mut self.bindings.reselect)
            && let Some(id) = &self.bindings.pinned
            && !up
            && !down
            && let Some(idx) = list.iter().position(|row| row.3.as_ref() == Some(id))
        {
            self.choice = idx;
        }
        let mut execute = None;
        let height = (ctx.content_rect().height() - 164.).clamp(80., 390.);
        ScrollArea::vertical().max_height(height).show(ui, |ui| {
            for (idx, (act, name, key, id, enabled)) in list.into_iter().enumerate() {
                let selected = idx == self.choice;
                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), ui.spacing().interact_size.y),
                    Layout::right_to_left(Align::Min),
                    |ui| {
                        if let Some(id) = &id {
                            self.key_button(ui, id, idx, f2 && selected);
                        }
                        let row = Button::selectable(idx == self.choice, &name)
                            .right_text("") // 名前を左に寄せる。
                            .min_size(vec2(ui.available_width().max(0.), 0.))
                            .truncate();
                        let hit = ui
                            .add_enabled(enabled, row)
                            .on_hover_text(format!("{name}  {key}").trim_end());
                        if let Spark(index) = act {
                            sparks::sample(ui, &hit, index);
                        }
                        // 左右に分けた操作名とキーを、読み上げでは一つの名前にする。
                        ctx.accesskit_node_builder(hit.id, |node| {
                            node.set_label(if key.is_empty() {
                                name
                            } else {
                                format!("{name}    {key}")
                            });
                        });
                        if selected && (up || down || r.changed() || f2) {
                            hit.scroll_to_me(None);
                        }
                        if enabled && (hit.clicked() || selected && enter) {
                            execute = Some(act);
                        }
                    },
                );
            }
        });
        let Some(action) = execute else { return };
        self.dialog = None;
        match action {
            New => self.leave(Exit::New),
            Open => self.pick_open(),
            Home => self.leave(Exit::Home),
            DuplicateProject => self.duplicate_project(),
            Card(i, item) => self.card_action(self.recent[i].entry.clone(), item),
            action => {
                let d = self.doc.as_mut().unwrap();
                match action {
                    Export => d.export.open = true,
                    Title => {
                        d.solo = false;
                        self.title
                            .begin(d.path.clone(), d.editor.project().name.clone());
                    }
                    Bound(index, graph) => d.run_key(&self.bindings.rows()[index].id, graph),
                    Restore => d.restore(),
                    PlacePhoto => d.place_photo(),
                    CopyLayer => d.duplicate_drawing(false),
                    Pin => {
                        if let Some(id) = d.state.compare.current(d.editor.project()) {
                            let pin = !compare::pinned(d.editor.project(), id);
                            d.apply_ops(vec![theo_core::Op::Set(
                                id.at("pinned"),
                                theo_core::Value::Bool(pin),
                            )]);
                        }
                    }
                    Disconnect => d.outside.disconnect(),
                    Reattach => d.start_part_drawing("reattach"),
                    Outside => d.outside.open = true,
                    Ask => d.state.compare.ask.open = true,
                    CopyProject => self.picker.start(Purpose::Copy, self.projects.clone()),
                    Folder => {
                        if let Err(e) = gallery::reveal(&d.path) {
                            d.error = reason(&e);
                        }
                    }
                    Past => d.visit("past"),
                    Compare => d.visit("compare"),
                    Solo => d.solo = !d.solo,
                    Fit => d.fit_view(),
                    Reset => d.reset(),
                    Pane(tab) => d.show_pane(tab.clone()),
                    ObjectMenu => {
                        d.show_pane(Tab::Layers);
                        d.state.scene.open_add = true;
                    }
                    ObjectSection(title) => {
                        d.show_pane(Tab::Settings);
                        d.state.scene.reveal_section(title);
                    }
                    Add => d.new_paint_layer(false),
                    Spark(index) => d.add_spark(index),
                    Layer(action) => d.run_layer_action(action),
                    Vector => d.add_drawing_layer(true),
                    Light => d.new_paint_layer(true),
                    Color => d.open_color(),
                    View(side) => scene::set_view(d, side),
                    Lock => {
                        let layer = &d.editor.project().layers()[d.selected_index()];
                        d.apply_ops(vec![theo_core::Op::Set(
                            layer.uid().at("fixed"),
                            theo_core::Value::Bool(!layer.fixed),
                        )]);
                    }
                    RenameLayer => d.rename_layer(),
                    Drive(id, name) => nodes::open_target(d, id.at(name)),
                    Wave(id, wire) => nodes::toggle_wave(d, id, wire),
                    Screen(id) => d.visit(id),
                    Menu(id) => {
                        d.solo = false;
                        if id != "scene-add" {
                            d.show_pane(Tab::Layers);
                        }
                        Popup::open_id(&ctx, Id::unique(id));
                    }
                    Cleanup => d.export.cleanup(),
                    Delete => d.edit(Edit::Delete),
                    Toggle => d.toggle(d.editor.project().workspace.selected),
                    Move(up) => d.move_selected(up),
                    AddMotion(id, field) => motion::add_motion(d, id.at(field)),
                    Freeze(id) => motion::fixed::start(d, id),
                    _ => unreachable!(),
                }
            }
        }
    }
}
