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
    Local(usize),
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
        let editor_id = Id::unique("command-editor");
        if self.focus {
            ctx.data_mut(|data| data.remove::<CommandEditor>(editor_id));
        } else if let Some(mut editor) = ctx.data(|data| data.get_temp::<CommandEditor>(editor_id))
            && let Some(d) = &mut self.doc
        {
            (editor.draw)(d, ui, editor.focus);
            if editor.focus {
                editor.focus = false;
                editor.select = true;
                ctx.request_repaint();
            } else if editor.select
                && let Some(id) = ctx.memory(|m| m.focused())
                && let Some(mut input) = TextEdit::load_state(&ctx, id)
            {
                // 今の値をそのまま打ち替えられるようにする。
                let end = text::CCursor::new(1 << 16);
                input
                    .cursor
                    .set_char_range(Some(text::CCursorRange::two(text::CCursor::new(0), end)));
                input.store(&ctx, id);
                editor.select = false;
            }
            ctx.data_mut(|data| data.insert_temp(editor_id, editor));
            return;
        }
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
        #[cfg(feature = "replay")]
        crate::ui::replay::field("操作検索", &r, &self.command);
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
        let query = normalize(self.command.trim());
        let additions = match &mut self.doc {
            Some(d) if !query.is_empty() && d.state.motion.open => motion::additions(d),
            _ => Vec::new(),
        };
        let mut local = Choices::default();
        if let Some(d) = &self.doc {
            if matches!(d.screen_id(), "canvas" | "scene") {
                d.layer_choices(&mut local);
                d.shape_choices(&mut local);
                d.mix_choices(&mut local);
                d.region_choices(&mut local);
                d.brush_choices(&mut local, &ctx);
                d.part_choices(&mut local);
                d.cel_choices(&mut local);
                d.letter_choices(&mut local);
                local.selected(drawing::ASK_LAYER, "レイヤー AI 依頼", |d| {
                    d.state.compare.ask.open = true
                });
                scene::choices(d, &mut local);
                motion::choices(d, &mut local);
                local.field(
                    vec![d.editor.project().layers()[d.selected_index()].uid()],
                    "opacity",
                    "レイヤー",
                );
            }
            nodes::choices(d, &mut local, &ctx);
            export::choices(d, &mut local);
            references::choices(d, &mut local);
            compare::choices(d, &mut local);
        }
        let history = Id::unique("command-history");
        let recent = ctx
            .data(|data| data.get_temp::<Vec<String>>(history))
            .unwrap_or_default();
        let mut list = Vec::new();
        let mut add = |act: Action, name: &str, key: &str, aliases: &str| {
            let id = match act {
                New => Some("new"),
                Solo => Some("solo"),
                Fit => Some("fit"),
                Bound(i, _) => Some(self.bindings.rows()[i].id.as_str()),
                _ => None,
            };
            let pinned = id.is_some() && id == self.bindings.pinned.as_deref();
            if matches_query(&query, name, key, aliases) || pinned {
                let enabled = match (act, id, &self.doc) {
                    (Restore, _, Some(d)) => !d.waiting(),
                    (_, Some("focus-object"), Some(d)) => !scene::selected(d).is_empty(),
                    (_, Some("group" | "ungroup"), Some(d)) => {
                        scene::can_group(d, id == Some("ungroup"))
                    }
                    (_, Some("undo"), Some(d)) => d.can_undo(),
                    (_, Some("redo"), Some(d)) => d.editor.can_redo(),
                    _ => true,
                };
                if !enabled && !pinned {
                    return;
                }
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
                        if item == "同じ場所に作品を複製" {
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
            add(Export, "書き出す", "", "保存先 書き出し export かきだし");
            add(Title, "作品名を変更", "", "名前を変える 改名 rename");
            add(
                Outside,
                "外部AIの接続設定",
                "",
                "外部からの操作 接続 CLI MCP",
            );
            if d.outside.connected() {
                add(Disconnect, "外のAIとの接続を切る", "", "切断 接続を切る");
            }
            add(Folder, "作品の場所を表示", "", "場所");
            add(
                CopyProject,
                "別の場所に素材ごとコピー",
                "",
                "別名 素材ごと別の場所にコピー",
            );
            if !d.waiting() {
                add(DuplicateProject, "同じ場所に作品を複製", "", "コピー");
                if !d.saving() && d.jobs.is_empty() {
                    add(
                        Cleanup,
                        "未使用の素材を「退避した素材」に移す",
                        "",
                        "退避 素材の整理",
                    );
                }
            }
            if matches!(d.screen_id(), "canvas" | "scene") {
                add(
                    Menu("layer-types"),
                    "追加するレイヤーを選ぶ",
                    "",
                    "追加 ドット絵 文字を重ねる このコマだけ描く 立体に描く 目印を置く 錆を描く 番号を描く",
                );
                add(
                    Menu("layer-more"),
                    "選択したレイヤーを編集",
                    "",
                    "一緒に直す複製 切り離す このレイヤーの案を頼む",
                );
                add(
                    Menu("scene-add"),
                    "立体を追加",
                    "",
                    "3D 球 箱 平面 円柱 円錐 輪 光 カメラ GLB",
                );
                add(Light, "加算のレイヤーを追加", "", "新しい層 光だけ");
                add(Vector, "線や形を描くレイヤーを追加", "", "ベクター");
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
                        "重ね方・グループ",
                        "",
                        "合成方法 通常 乗算 スクリーン オーバーレイ 加算 フォルダ",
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
                        "画面 並べ方 一つだけ直す 列 間隔 曲線 格子 円"
                    } else {
                        "画面"
                    };
                    add(Screen(id), name, "", words);
                }
            }
            add(PlacePhoto, "画像を配置", "", "写真 PSD PSB SVG");
            add(Past, "前の形", "", "履歴 戻す");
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
                if !references::available(d, id)
                    || id == "compare.discard"
                        && d.state.compare.current(d.editor.project()).is_none()
                    || matches!(id, "compare.menu" | "compare.overlay")
                        && !d.state.compare.has_variant()
                    || id == "references.rename"
                        && !d.state.references.can_rename(d.editor.project())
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
                    bindings::label(&ctx, id)
                };
                let words = format!(
                    "{id} {} {}",
                    row.words.join(" "),
                    match id {
                        "compare.discard" => "案を削除",
                        "compare.menu" => "捨てる 先頭に固定 写しを作る 案の名前を変更",
                        "references.add" => "画像・動画・曲を選ぶ",
                        "undo" => "取消 戻す 戻る もとにもどす undo",
                        "eraser" => "消す",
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
                let p = d.displayed();
                let all = |name| {
                    d.state
                        .selection
                        .iter()
                        .all(|&id| registry::applies(p, id, name))
                };
                add(ObjectSection("色"), "色", "", "物の色 材質 RGBA");
                if all("duotone") {
                    add(
                        ObjectSection("写真枠の色"),
                        "写真枠の色",
                        "",
                        "明るい色 暗い色 枠の中を二色にする",
                    );
                }
                if all("motion.size") {
                    add(
                        ObjectSection("動きの調整"),
                        "動きの調整",
                        "",
                        "動きの大きさ 動きの速さ",
                    );
                }
            }
            for (index, name) in sparks::NAMES.iter().enumerate() {
                add(
                    Spark(index),
                    name,
                    "",
                    "飛沫 火花 粒 パーティクル 天気 あめ ゆき レイヤーを追加",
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
        for (i, item) in local.0.iter().enumerate() {
            add(Local(i), &item.name, "", &item.words);
        }
        #[cfg(test)]
        if query.is_empty() {
            for (i, item) in local.0.iter().enumerate() {
                assert!(
                    !item.name.trim().is_empty()
                        && list.iter().any(
                            |(action, name, _, _, enabled)| matches!(action,Local(j) if *j==i)
                                && *enabled
                                && *name == item.name
                        ),
                    "検索にない操作: {}",
                    item.name
                );
            }
        }
        list.sort_by_cached_key(|(act, name, _, _, _)| {
            let selected = match act {
                Local(i) => local.0[*i].selection,
                Layer(_) | Lock | RenameLayer | Drive(..) | Wave(..) | Delete | Toggle
                | Move(_) | AddMotion(..) => true,
                Bound(i, _) => matches!(
                    self.bindings.rows()[*i].id.as_str(),
                    "delete" | "duplicate" | "group" | "ungroup" | "focus-object" | "ease"
                ),
                _ => false,
            };
            let normalized = normalize(name);
            // 「線」で「直線」のように、名前の半分以上が一致する道具も近い物として扱う。
            // ほかの操作は含めない。「捨てる」で案をすぐ捨てず、案のメニューを開く。
            let rank = if query.is_empty() || normalized == query {
                0
            } else if normalized.starts_with(&query) {
                1
            } else if query.chars().count() * 2 >= normalized.chars().count()
                && normalized.contains(&query)
                && REG.tools.iter().any(|t| t.name == name)
            {
                2
            } else {
                3
            };
            (
                recent.iter().position(|n| n == name).unwrap_or(usize::MAX),
                rank,
                !selected,
            )
        });
        #[cfg(test)]
        SEARCH_ROWS.with(|rows| {
            *rows.borrow_mut() = list.iter().map(|(_, name, _, _, _)| name.clone()).collect()
        });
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
                        let used = name.clone();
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
                            execute = Some((act, used));
                        }
                    },
                );
            }
        });
        let Some((action, used)) = execute else {
            return;
        };
        let mut recent = recent;
        recent.retain(|n| n != &used);
        recent.insert(0, used);
        recent.truncate(24);
        ctx.data_mut(|data| data.insert_temp(history, recent));
        if let Local(i) = action {
            r.surrender_focus();
            match local.0.swap_remove(i).target {
                Target::Run(run) => {
                    self.dialog = None;
                    run(self.doc.as_mut().unwrap());
                }
                Target::Edit(draw) => {
                    ctx.data_mut(|data| {
                        data.insert_temp(
                            editor_id,
                            CommandEditor {
                                draw,
                                focus: true,
                                select: false,
                            },
                        )
                    });
                    ctx.request_repaint();
                }
            }
            return;
        }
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
                    Disconnect => d.outside.disconnect(),
                    Outside => d.outside.open = true,
                    Ask => d.ask_ai(),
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

type DrawCommandEditor = std::sync::Arc<dyn Fn(&mut Doc, &mut Ui, bool) + Send + Sync>;
#[derive(Clone)]
struct CommandEditor {
    draw: DrawCommandEditor,
    focus: bool,
    select: bool,
}
enum Target {
    Run(Box<dyn FnOnce(&mut Doc)>),
    Edit(DrawCommandEditor),
}
struct Choice {
    name: String,
    words: String,
    selection: bool,
    target: Target,
}
#[derive(Default)]
pub(super) struct Choices(Vec<Choice>);
impl Choices {
    pub(super) fn run(&mut self, name: &str, words: &str, run: impl FnOnce(&mut Doc) + 'static) {
        self.0.push(Choice {
            name: name.into(),
            words: words.into(),
            selection: false,
            target: Target::Run(Box::new(run)),
        });
    }
    pub(super) fn selected(
        &mut self,
        name: &str,
        words: &str,
        run: impl FnOnce(&mut Doc) + 'static,
    ) {
        self.run(name, words, run);
        self.0.last_mut().unwrap().selection = true;
    }
    pub(super) fn edit(
        &mut self,
        name: &str,
        words: &str,
        draw: impl Fn(&mut Doc, &mut Ui, bool) + Send + Sync + 'static,
    ) {
        self.0.push(Choice {
            name: name.into(),
            words: words.into(),
            selection: false,
            target: Target::Edit(std::sync::Arc::new(draw)),
        });
    }
    /// 名前が当てはまる物を、別の一まとまりへ分ける。
    pub(super) fn split(&mut self, belongs: impl Fn(&str) -> bool) -> Self {
        let (taken, rest) = std::mem::take(&mut self.0)
            .into_iter()
            .partition(|c| belongs(&c.name));
        self.0 = rest;
        Self(taken)
    }
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn buttons(self, d: &mut Doc, ui: &mut Ui) {
        for item in self.0 {
            if ui.button(item.name).clicked()
                && let Target::Run(run) = item.target
            {
                run(d);
                ui.close();
                break;
            }
        }
    }
    pub(super) fn field(&mut self, ids: Vec<theo_core::Id>, key: &'static str, group: &str) {
        let Some(id) = ids.first() else { return };
        let Some(field) = theo_core::fields::fields_for(id.0).find(|f| f.name == key) else {
            return;
        };
        let name = format!("{group}の{}", field.label);
        self.edit(&name, key, move |d, ui, focus| {
            if let Some(row) = d
                .rows_for(ids.clone())
                .into_iter()
                .find(|r| r.field.name == key)
            {
                ui.push_id("search-field", |ui| {
                    if focus {
                        ui.data_mut(|data| {
                            data.insert_temp(Id::unique("search-field-focus"), true)
                        });
                    }
                    d.show_row(ui, &row, &REG);
                    ui.data_mut(|data| data.remove::<bool>(Id::unique("search-field-focus")));
                });
            }
        });
        self.0.last_mut().unwrap().selection = true;
    }
}

pub(super) fn focus_field(response: &Response) {
    if response
        .ctx
        .data_mut(|data| data.remove_temp::<bool>(Id::unique("search-field-focus")))
        .is_some()
    {
        response.request_focus();
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static SEARCH_ROWS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap(),
            '＋' => '+',
            _ => c,
        })
        .collect()
}
fn matches_query(query: &str, name: &str, key: &str, words: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let normalized_name = normalize(name);
    let mut text = normalize(&format!("{name} {key} {words}"));
    for (term, other) in [
        ("保存", "ほぞん save"),
        ("書き出す", "かきだす かきだし"),
        ("太さ", "ふとさ size"),
        ("手ぶれ補正", "手ブレ補正 補正 smoothing"),
        ("やり直", "やりなおす redo"),
        ("複製", "ふくせい duplicate copy コピー"),
        ("削除", "さくじょ delete remove 消す"),
        ("筆", "ふで ぶらし brush"),
        ("消しごむ", "けしごむ eraser"),
        ("色", "いろ color colour"),
        ("不透明度", "ふとうめいど 透明度 opacity alpha"),
        ("乗算", "じょうざん multiply"),
        ("直線", "ちょくせん line"),
        ("曲線", "きょくせん curve bezier"),
        ("長方形", "ちょうほうけい rectangle"),
        ("楕円", "だえん ellipse circle"),
        ("多角形", "たかくけい polygon"),
        ("囲む", "かこむ lasso"),
        ("選択", "せんたく select"),
        ("文字", "もじ text type"),
        ("すぽいと", "eyedropper pipette"),
        ("どっと", "pixel"),
        ("球", "きゅう sphere"),
        ("箱", "はこ cube"),
        ("円柱", "えんちゅう cylinder"),
        ("光", "ひかり light"),
        ("効果", "えふぇくと"),
        ("重ね方", "かさねかた blend mode"),
        ("見方", "みかた view"),
        ("名前", "なまえ rename"),
        ("固定", "こてい lock"),
        ("開く", "ひらく open"),
        ("表示", "ひょうじ show"),
        ("隠す", "かくす hide"),
        ("再生", "さいせい play"),
        ("やり直す", "やりなおし"),
        ("書体", "しょたい font"),
        ("間隔", "かんかく spacing"),
        ("残像", "ざんぞう onion skin"),
        ("計算", "けいさん node"),
        ("幅", "はば width"),
        ("高さ", "たかさ height"),
        ("透明度", "とうめいど transparency"),
        ("緩急", "かんきゅう easing"),
        ("太字", "ふとじ bold"),
        ("動き", "うごき motion animation"),
        ("色の差", "いろのさ tolerance"),
        ("全体を表示", "ぜんたいをひょうじ zoom to fit"),
        ("加算", "かさん add"),
        ("おーばーれい", "overlay"),
        ("すくりーん", "screen"),
        ("通常", "つうじょう normal"),
        (
            "透明部分を保護",
            "透明度をロック alpha lock lock transparent pixels",
        ),
        ("れいやー", "層 layer"),
        ("ますく", "mask"),
        ("見比べ", "みくらべ compare"),
        ("案を比べる", "みくらべ 比較 あんをくらべる compare"),
        ("資料", "しりょう reference"),
        ("時間", "じかん timeline たいむらいん"),
        ("回転", "かいてん rotate rotation"),
        ("大きさ", "おおきさ size scale"),
        ("移動", "いどう move translate"),
        ("材質", "ざいしつ まてりある material"),
        ("粗さ", "あらさ roughness"),
        ("金属度", "きんぞくど metallic metalness"),
        ("発光", "はっこう emission"),
        ("書き出", "かきだし export render"),
        ("効果", "こうか effect filter"),
        ("立体", "りったい 3d mesh"),
        ("拡大", "かくだい zoom"),
        ("aiに頼む", "依頼 たのむ prompt"),
    ] {
        if normalized_name.contains(term) {
            text.push(' ');
            text.push_str(&normalize(other));
        }
    }
    query.split_whitespace().all(|word| text.contains(word))
}
