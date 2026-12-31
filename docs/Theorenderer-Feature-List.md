# 一枚の絵を仕上げるまでにできること

開発版の画面から使える範囲を示す。番号は[全体計画](Theorenderer-Full-Plan.md)と各課題からたどるためのもの。試験の範囲は[受け入れ項目](../tests/ACCEPTANCE.md)を参照。

残っている項目だけは[残っていること](Theorenderer-Remaining.md)にまとめた。

「出来る」は画面から使え、作品に加えた変更が保存と書き出しに反映される範囲。資料・表示・履歴は制作の補助で、絵に含めない。「一部」は残る操作や検証を併記した。「まだ」は目的の操作に入口がない。試験欄は確認する箇所を示す。実装の判定と試験の合否は分けている。とくに26・31・41・44・47・83〜86・93・94・100・102は、現行版での一連の操作の合否を未確認。[検証記録](../tests/VALIDATION.md)で実測と未検証の範囲を確認できる。

[資料の曲](Theorenderer-Guide.md#曲から浮かんだ画を残す)は区間を繰り返し聴きながら描ける。前の絵に戻りたいときは[前の形](Theorenderer-Guide.md#絵を見ながら案を頼む)から探せる。

| 番号 | 作る人がしたいこと | 今できる範囲 | 入口 | 確認に使う試験 |
|---:|---|---|---|---|
| 1 | 海辺の場面を立体で見る | 出来る | 場面 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 2 | 空気の色を変える | 出来る | 場面 | [scene_evening_light](../crates/app/src/ui/scene.rs) |
| 3 | 物を選んで置き直す | 出来る | レイヤー・物の設定 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 4 | 手持ちの立体を置く | 出来る | 立体の読み込み | [scene_glb_pose](../crates/app/src/ui/scene.rs) |
| 5 | 今の絵を一枚で渡す | 出来る | 書き出し | [一枚と連番](../crates/app/src/ui/export/ui_tests.rs) |
| 6 | その場だけ相談するか次回も続けるか選ぶ | 出来る | AIに頼む | [依頼と採用](../tests/ACCEPTANCE.md#f6送る物を選び返事の一部を残す) |
| 7 | 依頼できない時も絵を守る | 出来る | AIに頼む | [依頼と採用](../tests/ACCEPTANCE.md#f6送る物を選び返事の一部を残す) |
| 8 | 同じ作品でキャンバスを行き来する | 出来る。大きさと長さが違うキャンバスを行き来し、別のキャンバスの絵をレイヤーに置く。選んだ物、時刻、見ていた位置、案はキャンバスごとに残る。 | 絵の上のタブと寸法欄 | [キャンバスから書き出す](../crates/app/src/ui/export/ui_tests.rs) |
| 9 | 形を増やす | 出来る | レイヤー・物の設定 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 10 | 重なった奥の物を選ぶ | 出来る | レイヤー・物の設定 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 11 | 複数をまとめて直す | 出来る | レイヤー・物の設定 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 12 | 階段の手すりだけ直す | 出来る | レイヤー・物の設定 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 13 | 構図を保って近づける | 出来る | 作業用の視点・完成画面 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 14 | 軸や面に沿わせる | 出来る | 作業用の視点・完成画面 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 15 | 位置と向きを数値で詰める | 出来る | レイヤー・物の設定 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 16 | 横から距離を見る | 出来る | 作業用の視点・完成画面 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 17 | 形だけ差し替える | 出来る | 形・材質 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 18 | 一緒に色を変えて戻す | 出来る | 形・材質 | [scene_shared_color](../crates/app/src/ui/scene.rs) |
| 19 | 見た目の効果を重ねる | 出来る | 光・効果 | [scene_effects](../crates/app/src/ui/scene.rs) |
| 20 | 残像で動きを見せる | 出来る | 光・効果 | [scene_effects](../crates/app/src/ui/scene.rs) |
| 21 | 自由に線を描く | 出来る | 筆・消しゴム | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 22 | 画素に揃えて描く | 出来る | 筆・消しゴム | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 23 | 線を一本ずつ消す | 出来る | 筆・消しゴム | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 24 | 線の一部を消す | 出来る | 筆・消しゴム | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 25 | 下地を傷めず隠す | 出来る | 筆・消しゴム | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 26 | 動く物に筆で描き、線を後から曲げる | 出来る。面に沿って点や取っ手を動かし、線の一部を消せる | 物に描く・選択 | [moving_cloth_draw_erase_undo_reopen_and_export](../crates/app/src/ui/tests/drawing.rs) |
| 27 | よく使う筆を呼び戻す | 出来る | 筆・色 | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 28 | 色を選び絵から拾う | 出来る | 筆・色 | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 29 | 図形を置き直す | 出来る | 描画道具・レイヤー | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 30 | 文字を重ねる | 出来る | 描画道具・レイヤー | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 31 | 写真や連番を作品に置く | 出来る。連番の長さを変え、一コマだけ取り出して描き直せる | 絵へドロップ・層の右クリック | [transparent_sequence_gap_retime_repaint_save_and_export](../crates/app/src/ui/tests/sequence.rs) |
| 32 | 描く層と重ね順を決める | 出来る | 描画道具・レイヤー | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 33 | 同じ絵を少しずらして使う | 出来る | 描画道具・レイヤー | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 34 | 細部を見て全体に戻す | 出来る | 作品の表示・取り消し | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 35 | 間違いを戻す | 出来る | 作品の表示・取り消し | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 36 | 再生して一コマずつ見る | 出来る | 時間の帯 | [動き](../crates/app/src/ui/tests/motion.rs) |
| 37 | 動かしたい値だけ記録する | 出来る | 時間の帯 | [動き](../crates/app/src/ui/tests/motion.rs) |
| 38 | 複数の物を動かす | 出来る | 時間の帯 | [動き](../crates/app/src/ui/tests/motion.rs) |
| 39 | 動き全体をずらす | 出来る | 時間の帯 | [動き](../crates/app/src/ui/tests/motion.rs) |
| 40 | 水門を周期で動かす | 出来る | 計算 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 41 | 資料を見ながら描き、色を拾う | 出来る。高さが足りないときは資料を絵に重ね、移動・拡縮できる。資料は出力に入らない | [資料と作品](Theorenderer-UX.md#資料を見ながら描く) | [references_three_cels_sampling_and_export_png](../crates/app/src/ui/tests/references.rs) |
| 42 | 好きな箇所を何度も残す | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 43 | 記録から元の資料に戻る | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 44 | 案の一部を採り、採る前の手直しに戻る | 出来る。採用前の絵を開き直した後も選べる | 案を比べる・前の形の「採用前」 | [compare_flow](../crates/app/src/ui/tests/compare.rs)・[adopting_after_a_manual_edit_can_restore_that_edit_after_reopening](../crates/app/src/ui/tests/past.rs) |
| 45 | 送る情報を先に見る | 出来る | AIに頼む | [依頼と採用](../tests/ACCEPTANCE.md#f6送る物を選び返事の一部を残す) |
| 46 | 提案の中身を確かめて使う | 出来る | AIに頼む | [依頼と採用](../tests/ACCEPTANCE.md#f6送る物を選び返事の一部を残す) |
| 47 | 前の作品を探し、写しで試す | 出来る。名前で絞って複製できる。実機のごみ箱は別途確認 | 作品一覧・… | [gallery_before_and_after](../crates/app/src/ui/tests/works_ui.rs) |
| 48 | 新作を作るか既存作品を開く | 出来る | 作品一覧・作業画面 | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 49 | 作業中の場所に戻る | 出来る | 作品一覧・作業画面 | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 50 | 欄を動かし広さを変える | 出来る | 作品一覧・作業画面 | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 51 | 作品だけを大きく見る | 出来る | 作品の表示・取り消し | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 52 | 資料を拡大して戻す | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 53 | 操作名で探して実行する | 出来る | 操作検索 | [キー](../crates/app/src/ui/tests.rs) |
| 54 | 慣れたキーで作業する | 出来る | 操作検索 | [キー](../crates/app/src/ui/tests.rs) |
| 55 | 作品を見ながら配線する | 出来る | 計算と配線 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 56 | 物体の設定から配線をたどる | 出来る | 計算と配線 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 57 | 計算を探して足す | 出来る | 計算と配線 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 58 | 線をつなぎ直す | 出来る | 計算と配線 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 59 | 広い配線図を整理する | 出来る | 計算と配線 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 60 | 数や色を直接決める | 出来る | 計算と配線 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 61 | 揺れを作る | 出来る | 計算 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 62 | 値の範囲と変化を整える | 出来る | 計算 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 63 | 二色の間を作る | 出来る | 計算 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 64 | 計算結果を絵に反映する | 出来る | 計算 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 65 | 同じ所を左右で見比べる | 出来る | 案を比べる | [比較](../crates/app/src/ui/tests/compare.rs) |
| 66 | 前後のキーを直す | 出来る | 時間の帯 | [動き](../crates/app/src/ui/tests/motion.rs) |
| 67 | 保存時点とその後の続きを分ける | 出来る | 作品一覧・作業画面 | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 68 | 仮の形で構図を試す | 出来る | 立体の追加 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 69 | 自分で一組にまとめて並べる | 出来る | レイヤー・物の設定 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 70 | 完成画面の構図を決めて残す | 出来る | 作業用の視点・完成画面 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 71 | 質感を素材ごとに作る | 出来る | 形・材質 | [scene_shared_color](../crates/app/src/ui/scene.rs) |
| 72 | 影の落ち方を決める | 出来る | 光・効果 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 73 | 空と遠景を作る | 出来る | 光・効果 | [scene_screen](../crates/app/src/ui/scene.rs) |
| 74 | 読み込んだ人物のポーズを選ぶ | 出来る | 立体の読み込み | [scene_glb_pose](../crates/app/src/ui/scene.rs) |
| 75 | 囲んだ範囲を直す | 出来る | 選択・変形 | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 76 | 選択した絵を変形する | 出来る | 選択・変形 | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 77 | 輪郭そのものを作り直す | 出来る | 選択・変形 | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 78 | 筆圧と画材を調整する | 出来る | 筆・色 | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 79 | 色を繰り返し使う | 出来る | 筆・色 | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 80 | 粗い背景に鮮明な文字を置く | 出来る | 描画道具・レイヤー | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 81 | 一瞬だけ別の絵にする | 出来る | 描画道具・レイヤー | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 82 | 立体の前後に絵を重ねる | 出来る | 描画道具・レイヤー | [描画](../crates/app/src/ui/tests/drawing.rs) |
| 83 | 縦の題字を組み、選んだ語だけ整える | 出来る。部分ごとに書体や色を変え、ふりがなを付けられる | 文字・縦書き・範囲選択 | [vertical_title_keeps_the_selected_word_through_insertion_move_and_export](../crates/app/src/ui/tests/drawing.rs) |
| 84 | PSDの層を動かし、原画の修正を取り込む | 出来る。位置とキーを残して読み直せる。[一枚にまとめる場合と色の制限](Theorenderer-Drawing.md#別のソフトで描いた絵を層ごとに動かす)がある | 画像を配置・層の右クリック「読み直す」 | [drop_move_reload_and_export_psd](../crates/app/src/ui/tests/psd.rs) |
| 85 | 画面表示を組み立てる | 出来る。棒と円のゲージ、数字、枠、横に並ぶ枠を置き、値や絵を変える。組の並びと画面比率を試せる。ばらした部品も保存と書き出しに残る。 | 追加・画面表示、絵の上の比率 | [blank_to_export_with_a_keyed_meter](../crates/app/src/ui/tests/panels.rs)、[portrait_reveals_a_long_title_before_exporting_the_corrected_picture](../crates/app/src/ui/tests/fitting.rs) |
| 86 | 絵や文字を立体に追従させる | 出来る。絵、文字、目印を物の上の点に付け、画面を向く、視点を向く、板から選べる。物の後ろに隠すこともできる | 層の行の右クリック・選択 | [draw_on_blank_attach_to_ball_release_undo_and_export](../crates/app/src/ui/tests/drawing.rs) |
| 87 | 状態や登場物を入れ替えて試写する | 出来る。選んだ物の見た目をまとめて替え、基本形や色の切り替えをコマに置ける。立体を作品内から選べる。 | レイヤー | [switch_shape_on_a_frame_keep_the_path_and_export](../crates/app/src/ui/tests/motion.rs) |
| 88 | 時間の範囲と速さを決める | 出来る | 時間の帯 | [動き](../crates/app/src/ui/tests/motion.rs) |
| 89 | 動く道筋を絵の上で直す | 出来る | 時間の帯 | [動き](../crates/app/src/ui/tests/motion.rs) |
| 90 | 光や色、表示にも動きを付ける | 出来る | 時間の帯 | [動き](../crates/app/src/ui/tests/motion.rs) |
| 91 | 止まる瞬間をまとめてずらす | 出来る | 時間の帯 | [動き](../crates/app/src/ui/tests/motion.rs) |
| 92 | 揺れと追従を残して手直しする | 出来る。絵の上で位置を直し、丸を引いて時点や前後の長さを変える。直した所は保存と書き出しに残る。 | 移動経路・時間の帯 | [retouch_ball_on_path_then_reopen_and_export](../crates/app/src/ui/tests/motion.rs) |
| 93 | 歩きながら腕を振る | 出来る。GLBの動きをつなぎ、選んだ部位に重ねて強さを変えられる。骨格差の補正はない | 立体の動き一覧・時間欄の上下段 | [walk_crossfade_and_wave_export](../crates/app/src/ui/scene.rs) |
| 94 | 飛沫や火花を散らす、雨や雪を降らせる | 出来る。点・線・囲み・立体の投影面から散らす。停止時と出力時は再生用の間引きをしない | 追加・粒の詳細 | [sparks_seek_and_export](../crates/render/src/sparks.rs) |
| 95 | 用途を変えて同じ操作で組む | 出来る | 計算と配線 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 96 | 同じ規則で形や文字を並べる | 出来る。文字は一字・語・行ごとに、線・円・描いた線に沿わせて順に動かせる。 | 計算・文字の設定 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 97 | 形状を計算で作る | 一部。閉じた線を面にし、輪郭を押し出せる。寸法は計算で動かせる。作った面や押し出した上面に物をばらまける。設定の「形」で箱の角を丸め、絵の上で選んだ平らな面を取っ手か数値で押し出せる。二つの形の足し引き・共通部分、立体全体への配置を追加。寸法を引く間は前の絵を残し、最新の計算が済むと絵と選択用の面を一緒に替える。球や角を丸めた箱を切っても面にすき間が残らない。大きな場面を本物の窓で動かす確認は残る。 | 設定の「形」・計算 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 98 | 要素ごとに属性を変える | 出来る。描いた線や閉じた形の点、並べた物の位置、色、大きさ、濃さ、時間のずれを変え、名前を付けた複数の数を計算に使う。囲み選択とShiftでまとめて直す。別の作品へ写しても同じ絵になる。 | 計算 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 99 | 生成した一本だけ直す | 出来る。絵で選んだ複製だけ位置や色を変えられる。 | 並べて複製・計算の「複製ごとの値」 | [配線](../crates/app/src/ui/tests/nodes.rs) |
| 100 | 揺れの一部を固定して直す | 出来る。元の値を変えても区間内を保ち、キーに変えて直せる | 時間欄・帯の右クリック | [freeze_spring_edit_one_key_and_export](../crates/app/src/ui/tests/motion.rs) |
| 101 | 処理の途中を調べる | 出来る。配線と口で今の値を読み、複数を留められる。同じ型の出力先があるときは途中の絵を拡大できる。 | 計算 | [nodes_inspect_from_blank_to_export](../crates/app/src/ui/tests/nodes.rs) |
| 102 | 別の作品に同じ動きを付ける | 出来る。計算とキーを棚に残し、別の物で試して速さを直せる | 棚に入れる・資料の棚 | [change_swing_speed_in_another_picture_and_export](../crates/app/src/ui/tests/calculation_shelf.rs) |
| 103 | 自分の関数を組み込む | 出来る。式を書き直すたびに今の絵で試し、間違えた行を示す。間違えている間も前の絵が残る | 数式ノード → 今の絵で HLSL を試す | [式の編集](../crates/app/src/ui/nodes/hand.rs) |
| 104 | 自作の式を材質や効果として保存する | 出来る。材質、レイヤー、組、絵全体に掛け、別の作品へ写しても同じ絵になる | [棚の式](Theorenderer-Hand-HLSL.md) | [写し貼りと書き出し](../crates/app/src/ui/scene/effects/transfer_tests.rs) |
| 105 | 文字にも画面にも同じ効果を掛ける | 出来る。文字や線の形を窓にして後ろの絵を変え、同じ効果を別の層へ貼れる。[操作](#層の形から後ろの絵を変える) | 効果 | [効果](../crates/app/src/ui/scene.rs) |
| 106 | 資料の出所と原本を保つ | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 107 | 動画の気になる瞬間を残す | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 108 | 好きな範囲と前後関係を囲む | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 109 | 資料と作品の配色や構図を測る | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 110 | 動きの間と速さを比べる | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 111 | 手持ちから似た例や反例を探す | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 112 | 頼んだときだけ別分野の例を外から探す | 一部。公式ページを確認できた例を紹介画像で見比べ、出所と理由と一緒に棚に入れる。Windowsでは本物のCodexで通した。MacとLinuxの窓での確認が残る | AIに頼む → 別分野の例を探す | [偽の返事で選択、再読込、書き出し](../crates/app/src/ui/tests/research.rs) |
| 113 | 好きと今回使うものを分ける | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 114 | 先に自分の言葉で理由を残す | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 115 | 好きな一要素を別案で試す | 出来る | 資料 | [資料](../crates/app/src/ui/tests/references.rs) |
| 116 | 別の制作ソフトの工程を完成画面から復元する | 出来る。資料の一枚や動画の一コマから作り方を聞き、選んだ手順を案にする。複数の項目、効果一つ、直上のレイヤー一枚をまとめて比べ、採る | 資料・AIに頼む | [工程を選ぶ](../tests/ACCEPTANCE.md#f6送る物を選び返事の一部を残す) |
| 117 | 普段の会話から今の選択を直す | 出来る。アプリの中で続くCodexの会話に、選び直した物の絵と範囲を送れる。ふだん使う外のAIの会話からは、今の選択を読んで案を置ける。アプリから外の会話へ文を送る入口は、相手側にない | AIに頼む、外部AIの接続設定 | [接続範囲](../tests/ACCEPTANCE.md) |
| 118 | 頼める範囲と反映の許可を決める | 出来る | AIに頼む | [依頼と採用](../tests/ACCEPTANCE.md#f6送る物を選び返事の一部を残す) |
| 119 | 待ちながら手を動かす | 出来る | AIに頼む | [依頼と採用](../tests/ACCEPTANCE.md#f6送る物を選び返事の一部を残す) |
| 120 | 別の案の良い所を組み合わせる | 出来る | 案を比べる | [比較](../crates/app/src/ui/tests/compare.rs) |
| 121 | 手で付けた動きもまとめて直してもらう | 出来る | AIに頼む・比較 | [依頼と採用](../tests/ACCEPTANCE.md#f6送る物を選び返事の一部を残す) |
| 122 | 外で直した内容と衝突しないようにする | 出来る | AIに頼む・比較 | [依頼と採用](../tests/ACCEPTANCE.md#f6送る物を選び返事の一部を残す) |
| 123 | 気になる案を後で開く | 出来る | 案を比べる | [比較](../crates/app/src/ui/tests/compare.rs) |
| 124 | どの入口でも同じ値を直す | 出来る。キー、配線、画面の部品、レイヤーの追加と重なり順を、どの入口からも案で受け取り、比べて採る | 外部接続・AIに頼む | [案の採用と書き出し](../crates/app/src/ui/tests/panels.rs) |
| 125 | 古い作品を残して形式を移す | 出来る。版1を残して移行し、未知の版は上書きしない | 作品を開く・保存 | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 126 | 保存が止まっても絵を取り戻す | 出来る | 作品の保存と再開 | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 127 | 作品と一緒に素材を移す | 出来る | 作品の保存と再開 | [基本操作](../crates/app/src/ui/tests/p0.rs) |
| 128 | 見たままの色と透明度で出す | 出来る | 書き出し | [一枚と連番](../crates/app/src/ui/export/ui_tests.rs) |
| 129 | 透過連番を渡す | 出来る | 書き出し | [一枚と連番](../crates/app/src/ui/export/ui_tests.rs) |
| 130 | 動画を渡す | 出来る | 書き出し | [動画の再読込](../crates/media/src/encode.rs) |
| 131 | 大きな絵を動かしながら見る | 一部。差分を描き直す。大きな作品の[再生計測](tasks/play-speed.md)は環境別の確認が残る | 再生 | 未確認 |
| 132 | 各OSで単体で絵を作る | 一部。配布版ごとの起動と操作の確認範囲は[今の状態](../README.md#今の状態)を参照 | 作品一覧 | [OS別](../tests/ACCEPTANCE.md) |
| 133 | 絵全体、レイヤー、物の色を調整する | 出来る。五つの値をキーや計算で動かす | 効果 → 色 → 色を調整 | [色を調整](../tests/ACCEPTANCE.md#色を調整) |
| 134 | 動きの節目に名前を付けて戻る | 出来る。キャンバスごとの印にキーと帯を合わせる | タイムラインの「印を付ける」 | [保存と書き出し](../crates/app/src/ui/tests/sequence.rs) |
| 135 | 一枚に並べたコマを順に動かす | 出来る。元画像を残し、等分した絵を連番と同じ速さの設定で動かす | 画像レイヤーを右クリックして「コマに分ける」 | [コマの順と拡大](../crates/app/src/ui/tests/sequence.rs) |
| 136 | 空や光を滑らかに塗って動かす | 出来る。直線と円、囲み、2〜8色、両端と各色のキー。移動、回転、拡大のキー | グラデーション | [保存と書き出し](../tests/ACCEPTANCE.md) |
| 137 | 立体の一部だけを光らせ、つやや凹凸を描く | 出来る。筆跡を面に付け、レイヤーごとに隠して比べる | [立体に描く](Theorenderer-Guide.md#立体の一部に光やつやを描く) | [painted_materials_follow_the_ball_and_survive_png_export](../crates/app/src/ui/tests/drawing.rs) |
| 138 | 題字を中央に置き、札の間をそろえ、絵を反転する | 出来る | レイヤーの右クリック、操作の検索、選択 | [位置と向き](../crates/app/src/ui/tests/arrangement.rs) |
| 139 | 三分割、中央、余白、升目を重ねて位置を決める | 出来る | 表示を変える | [表示と出力](../crates/app/src/ui/tests/arrangement.rs) |
| 140 | 夕日の強い光を金属に映し、周りの物も照らす | 出来る | 光と空、環境画像、HDRのドロップ | [取り込みから書き出しまで](../crates/app/src/ui/scene.rs) |
| 141 | 言葉で頼んだ輪郭を絵の上で選び、囲みの中だけ塗り替える | 出来る | 囲む → AIに囲んでもらう | [囲みから書き出しまで](../crates/app/src/ui/compare/ask/flow.rs) |
| 142 | SVGの紋章を置き、輪郭の点を直す | 一部。文字はアプリの日本語書体を使う | 絵へドロップ、画像を配置 | [紋章の編集と書き出し](../crates/app/src/ui/tests/svg.rs) |
| 143 | 線で囲んだ所や選んだ範囲を塗る | 出来る。色の差で広がりを決める | 塗りつぶし、囲む → 塗りつぶす | [舟を塗る台本](../tests/piece.txt) |
| 144 | 決めた一点を中心に、絵や光を回し続ける | 出来る。途中のコマでも点がずれない | 回転、倍率 | [光が灯りの先に留まる](../crates/app/src/ui/scene.rs) |
| 145 | 一枚ずつ描いて動かし、描いた絵ごと画面を横切らせる | 出来る | タイムラインの「次の絵を描く」「写して次の絵へ」 | [羽ばたきを描く台本](../tests/flip.txt)、[並べ替えと開き直し](../crates/app/src/ui/tests/sequence.rs) |
| 146 | 別々に描いた場面をつなぎ、一本の映像にする | 出来る。順番と長さを変え、元の絵を直すと映像にも出る。前の場面に重ねて次の場面を現せる | 絵の上の「順につなぐ」、時間の帯 | [二つの場面をつなぐ台本](../tests/cuts.txt)、[重なって現れる色](../crates/render/src/drawing.rs)、[並べ替えと開き直し](../crates/app/src/ui/tests/sequence.rs) |

## 層の形から後ろの絵を変える

文字や線の輪郭を残したまま、下の絵がどう見えるかを比べたい。層を選び「効果」を開き、「後ろをぼかす」「後ろをゆがめる」「後ろを二色にする」の一つを押す。元の塗りは窓の形に使う。効果を隠すと元の塗りに戻る。絵全体と立体の物にはこの三つを出さない。

[Sketch](https://www.sketch.com/docs/components-and-styles/styling/effects/layer-and-background/) は効果の追加と背景ぼかしの選択の二手。塗りを透かし、効果の印から強さを開く。[Adobe XD](https://helpx.adobe.com/id_en/xd/desktop/design/masking-and-effects/background-blur.html) は背景ぼかしを選び、量、明るさ、不透明度を調整する。比較した説明では共通の初期数値を確認できない。ここでは層の選択後に二手で塗りを窓にし、既存の効果と同じ強さ100%から始める。強さの横でキーを付け、右クリックで計算を選ぶ。

レイヤーの右クリックで「効果を写す」「効果を貼る」。同じ種類があるときは貼り先の値を残す。「薄くする」は従来と同じく初期値50%で、層の不透明度または最後の合成に反映する。背後の効果だけを重ねた場合は、変わったタイルを囲む範囲と周囲を計算し直す。ほかの画像効果や組の合成などで範囲を限定できないときは全体を描き直す。動作、旧作品の画素、筆の速度、二つの画面幅は未検証。
