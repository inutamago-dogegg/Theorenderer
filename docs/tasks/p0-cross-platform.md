# 依頼: Mac と Linux でも動く作りにする

2026-12-25に本人が、Windows版、Mac版、Linux版の配布を希望した。これまでのWindows専用(D34)は置き換える。Windowsで通っていることは変えない。配布物を作る仕組みと版の番号は別のPRが受け持つので、ここでは作らない。

## 直すこと

- **描画**　HLSLを唯一の元にする。版を固定したDXCで、DXIL(Direct3D 12用)とSPIR-V(Vulkan用)を作る。MacではSPIR-Vをwgpuの変換でMetalに渡す。Mac用の公式DXCがないため、変換済みのファイルをリポジトリに置き、普段のビルドではDXCを不要にする。元のHLSLと変換済みの中身がずれたら自動試験で落とす。
- **装置の選択**　Windowsは今までどおりDirect3D 12。LinuxはVulkan、MacはMetal。GPUがないときのWARPはWindowsだけ。Linuxの自動試験はMesaのlavapipeを使う。
- **OSの機能**　`windows` crateを使う所をWindowsだけに限り、フォルダを選ぶ画面と「ドキュメント」の場所は、各OSの標準を使うcrateに寄せる。設定の場所は各OSの慣習に従う。日本語フォントは各OSに入っているものを探し、見つからないときの動きを決めて報告する。MacではCtrlの代わりにCmdを使い、表示するキーもCmdにする。
- **保存**　最後の入れ替え、ファイルロック、書き終わりの保証が、MacとLinuxでも同じ約束を守ること。Windowsだけの処理の隣に、ほかのOSで何が代わりになるかを確かめる。
- 作品フォルダは、どのOSで作っても別のOSで開ける。

## 自動試験

`windows-latest` は今の全試験。`ubuntu-latest` でも全試験を動かす。`macos-latest` は無料枠の消費が大きいので、mainへの取り込み後と手動実行だけにし、ビルドと画面なしの試験を動かす。WindowsとLinuxで同じ作品をPNGにして比べ、差があれば大きさを報告する。条件を黙って緩めない。

## 報告

20行以内。変えた所、OSごとの試験結果、画素の差、確かめられなかった点。
