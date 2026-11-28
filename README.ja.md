<p align="center"><img src="assets/logo.svg" alt="WinRust" width="120"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>Rust で作り直した Windows シェル。</b><br>
タスクバー、スタート、ファイル マネージャー、設定、タスク マネージャー、検索を、GPU で描画される小さなネイティブ プログラムとして実装しました。<br>
<sub>RE エディション · Obsidian デザイン</sub></p>

<p align="center">
  <img alt="Windows 10 と 11、x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0f172a?logo=windows&logoColor=white">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024%20edition-0f172a?logo=rust&logoColor=white">
  <img alt="Direct2D と DirectComposition で描画" src="https://img.shields.io/badge/drawn%20with-Direct2D%20%C2%B7%20DirectComposition-0f172a">
  <img alt="ライセンス MIT または Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-0f172a">
</p>

<p align="center">
  <a href="https://github.com/limeflash/winrust-re/releases/latest"><b>ダウンロード</b></a> ·
  <a href="#インストール">インストール</a> ·
  <a href="#ツアー">ツアー</a> ·
  <a href="#仕組み">仕組み</a> ·
  <a href="#数値">数値</a> ·
  <a href="#開発者向け">開発者向け</a>
</p>

<p align="center"><a href="README.md">English</a> | <a href="README.ru.md">Русский</a> | 日本語 | <a href="README.pt-BR.md">Português (Brasil)</a> | <a href="README.zh.md">简体中文</a></p>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/hero-light.webp">
  <img alt="Obsidian デザインで、フローティング バーの上に重なったファイル マネージャーとタスク マネージャー" src="docs/screenshots/hero.webp">
</picture>

<p align="center"><sub>このページのすべての画像は、プログラム自身がヘッドレスでデモ データから描画したものです（<code>--render</code>、<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>）。GitHub のテーマに合わせて配色が変わります。</sub></p>

> [!WARNING]
> WinRust は Windows 検索を無効にし、タスクバーを隠し、Explorer の代わりにシェルになることもあります。exe にはコード署名がないため、SmartScreen が警告を表示します。インストール前に復元ポイントが作成され、アンインストール時にすべての変更が元に戻りますが、まずは予備のマシンか仮想マシンでお試しください。

## 主な機能

| | プログラム | 概要 | 置き換え対象 |
|---|---|---|---|
| ▣ | **topbar** | すべてのモニターに表示されるバー。スタートと検索、クイック設定、通知センター、カレンダー、タスク ビューと仮想デスクトップ、ジャンプ リスト、ウィンドウ プレビュー、Alt+Tab、Win+X、スクリーンショットと画面録画のツール | タスクバーとそのフライアウト |
| ▤ | **rust-explorer** | タブ、プレビュー ウィンドウ、独自のコピー機能と ZIP エンジンを備えたファイル マネージャー。デスクトップも描画します | エクスプローラー（任意でシェルとして置き換え） |
| ⚙ | **rust-settings** | ディスプレイ、サウンド、電源、ネットワーク、Bluetooth、アプリ、既定のアプリ、通知、プライバシー、キーボードとマウス、日付と時刻、個人用設定、Windows Update | それらのページの Windows 設定 |
| ◔ | **rtaskmgr** | プロセス、パフォーマンス、アプリの履歴、スタートアップ、ユーザー、詳細、サービスに加え、スピード（ゲームと作業のプロファイル）と「何が遅い？」 | タスク マネージャー（Ctrl+Shift+Esc） |
| ⌕ | **rust-search** | すべての NTFS ドライブを数ミリ秒で検索。Alt+Space | Windows 検索 |
| ▦ | **WinRust Disk** | MFT から直接読み取った、ディスク使用量のマップ | — |
| ◐ | **フォト ビューアー** | 高速なビューアー。EXIF の回転に対応し、「プログラムから開く」に表示 | — |
| ⬇ | **インストーラー** | 1 つの exe。Express または カスタム、5 言語、署名付きアップデート、すべてを元に戻すボタンが 1 つ | — |

ほかにも、**rs-shell**（Explorer 以外がシェルのときにセッションを維持）、**reshell**（デスクトップのホットキーと、バーが停止したときにタスクバーを戻すウォッチドッグ）、**rs-du**（30 日間の隔離付きディスク クリーナー）、そしてコマンド ラインのみの **debloat**（テレメトリ、Copilot、Recall、広告を無効化。元に戻せます）と **purge**（同梱の Store アプリを削除。元に戻せず、事前に一覧を表示）があります。ターミナルも開発中で、VT コアと ConPTY レイヤーは完成してテスト済みです。

## ツアー

<table>
<tr>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/explorer-light.webp"><img alt="ファイル マネージャー" src="docs/screenshots/explorer.webp"></picture>
<p><b>ファイル マネージャー。</b> タブ、プレビュー ウィンドウ、空き容量付きのドライブ、割り当てたネットワーク ドライブ。どのプログラムからでも「フォルダーで表示」を使うと、ファイルを選択して中央に表示します。更新してもスクロール位置と選択は保たれ、<code>.zip</code> はフォルダーのように開けます。</p>
</td>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/taskmgr-light.webp"><img alt="タスク マネージャー" src="docs/screenshots/taskmgr.webp"></picture>
<p><b>タスク マネージャー。</b> アプリごとにまとめたプロセスを CPU、メモリ、ディスク、ネットワーク、GPU の使用率とともに表示。効率モードに対応し、ツリー全体の終了も可能。パフォーマンス、アプリの履歴、各項目が起動を遅らせた時間付きのスタートアップ アプリ、ユーザー、詳細、サービスも備えます。</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/settings-light.webp"><img alt="設定、ディスプレイ" src="docs/screenshots/settings.webp"></picture>
<p><b>設定。</b> 解像度、リフレッシュ レート、拡大率、HDR、複数ディスプレイの配置（ドラッグで変更）。表示モードを変更するたびに確認が入り、15 秒後には自動的に元に戻ります。</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/settings-network-light.webp"><img alt="設定、ネットワーク" src="docs/screenshots/settings-network.webp"></picture>
<p><b>ネットワーク。</b> すべてのアダプターの Wi-Fi（パスワードまたは 802.1X）、アドレス付きのイーサネット、VPN とプロキシ、機内モード。すべて文書化された Win32 API で処理し、コマンドは一切実行しません。</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/taskmgr-speed-light.webp"><img alt="タスク マネージャー、スピード" src="docs/screenshots/taskmgr-speed.webp"></picture>
<p><b>スピード。</b> ゲームと作業のプロファイル。バックグラウンドのサービスを停止し、あとで再開します（ゲーム プロファイルの間、コアを占有し続けるバックグラウンド プログラムには効率モードを適用）。待機中のメモリの解放、バックグラウンドの作業の削減、NTFS の高速化、広告をブロックする hosts ファイル、ゲーム向けの VBS の無効化（事前に確認）。すべての切り替えはオプトインで、アンインストール時に元に戻ります。</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/disk-light.webp"><img alt="WinRust Disk" src="docs/screenshots/disk.webp"></picture>
<p><b>WinRust Disk。</b> ドライブ全体のツリーマップを数秒で表示。データは MFT から読み取ります。削除時には、システム フォルダーを拒否するチェックを行います。</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/photos-light.webp"><img alt="フォト ビューアー" src="docs/screenshots/photos.webp"></picture>
<p><b>フォト ビューアー。</b> 約 47 ms で開き、ウィンドウの作成中に画像のデコードを進めます。フィルム ストリップ、詳細、「壁紙に設定」を備えます。</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/installer-light.webp"><img alt="インストーラー" src="docs/screenshots/installer.webp"></picture>
<p><b>インストーラー。</b> コンポーネントを選ぶと、それぞれのライブ プレビューが表示されます。Express は安全な構成をインストールし、エクスプローラーはそのまま残します。</p>
</td>
</tr>
</table>

## カスタマイズ

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/bar-shapes-light.webp">
  <img alt="バーの 3 つの形: Classic、Floating、Dock" src="docs/screenshots/bar-shapes.webp">
</picture>

- **3 つの形:** Classic（端から端まで）、Floating（内側に配置し、角丸と影を付ける）、Dock（ボタンの幅に合わせた中央のピル型）。
- **ライト、ダーク、自動**（Windows に追従）、5 つのアクセント（青、ティール、ライラック、アンバー、ローズ）または任意の色、バーの不透明度、見た目一式を保存できるテンプレート。
- **バーの位置を自由に:** 下、左、右の端。3 つのサイズ。自動的に隠す。ボタンは Windows 10 のように左端に寄せるか、スタートだけを左隅に置く。固定したボタンはドラッグで並べ替え可能。モニターごとにバーを表示でき、そのモニターのウィンドウだけ、またはすべてのウィンドウを表示できます。Ctrl+Alt+W で開いているウィンドウをタイル表示、Ctrl+Alt+T でターミナルを開きます。
- **アニメーション** は完全、軽減、オフから選択。**言語:** English、Русский、日本語、Português (Brasil)、简体中文に、その場で切り替え可能。

すべての設定は、バー左端の歯車から開けます。

## 仕組み

WinRust の特徴を決めている設計判断と、その理由です。

1. **すべてのプログラムに共通の描画レイヤー。** `ui/`（`winrust-ui`）は独自実装です。描画には Direct2D と DirectWrite、バーとそのパネルには DirectComposition、独自のウィンドウ フレーム（16 px の角丸、影、Snap レイアウトのヒットテスト）、ウィジェット（テキスト フィールド、リスト、スクロール、オーバーレイ）を備えます。ウィジェットのロジックは、ウィンドウなしでテストできるモデルに分かれています。.NET も WebView も Electron も使わず、各アプリは数十ミリ秒で起動します。
2. **テストできる画像。** どのウィンドウもウィンドウなしで PNG に描画できます（`--render`）。すべての状態を両方のテーマと 2 つの拡大率で確認でき（`--render-all`）、ライブ経路との整合性を確認し（`--selftest`）、フレームの描画時間を計測できます（`--bench`）。インストーラーとファイル マネージャーは、偽のバックエンドに対してメッセージの流れ全体をユニット テストで実行しています。上の画像はすべてこの経路から生成したものです。
3. **Explorer なしのシェル。** rust-explorer をシェルにすると、`rs-shell` がデスクトップ、自動起動プログラム、サインイン時の引き継ぎを担当してセッションを維持します。一部の Windows のページは、Explorer がシェルのときしか開けないストア アプリです。そうしたページの間だけ、Explorer を *貸し出し*ます。ユーザーの通常のトークンで実行し、バーがまずシェルの「taskman」ロールを引き渡します。この引き継ぎがないと、Windows はそのページのウィンドウを、見えないまま実行し続ける状態（クローク）にしてしまいます。
4. **起動するプログラムには通常の権限。** バーは昇格して実行されることがありますが、起動するプログラムにはセッション本来のトークン（通常権限の親プロセス）が渡されるため、起動したアプリが管理者権限を継承することはありません。
5. **ポーリングではなくイベント。** バーはタイマーでウィンドウを列挙する代わりに WinEvent フックに従います。フォルダーは監視され、フレームはモニターのリフレッシュ レートに合わせてコンポジターが刻み、何も変わらないときは描画しません。サインイン時に一時的に Explorer が現れた場合、バーは画面を奪い合うことなく、すべてのモニターのタスクバーを隠します。
6. **必要な場所は速く。** rust-search は NTFS の Master File Table を直接読み取り、USN 変更ジャーナルで最新状態を保ちます。ファイル マネージャーは独自のコピー機能（SSD では並列、大きなファイルはバッファーなし、すべての転送が完了してから元ファイルを削除）、独自の ZIP エンジン（deflate をすべてのコアで実行）、7z の展開に対応します。
7. **すべて元に戻せます。** 変更前に元の値をすべて保存し、アンインストール時に戻します。戻しに失敗した場合はバックアップを残して再試行できるようにし、捨てることはありません。バーが停止した場合は reshell がタスクバーを戻します。アップデートは ed25519 で署名されたマニフェストと、すべてのファイルの SHA-256 で構成され、インストール済みのものより古いバージョンは適用しません。
8. **すべてのモニター、すべての DPI。** モニターごとに 1 つのバー、モニターごとの DPI 対応（v2）、各モニターでのデスクトップ アイコンとファイルのドロップに対応。

```mermaid
flowchart LR
  installer["plugin-launcher.exe<br/>インストーラー · アップデーター · 取り消しジャーナル"]
  subgraph shell["シェル"]
    bar["topbar<br/>バー · スタート · パネル"]
    rsshell["rs-shell<br/>セッション維持"]
    reshell["reshell<br/>ホットキー · ウォッチドッグ"]
    explorer["rust-explorer<br/>ファイル マネージャー · デスクトップ"]
  end
  subgraph apps["アプリ"]
    settings["rust-settings"]
    taskmgr["rtaskmgr"]
    search["rust-search<br/>rs · rs-launcher"]
    disk["WinRust Disk"]
    photos["フォト ビューアー"]
  end
  ui[("winrust-ui<br/>Direct2D · DirectComposition · ウィジェット")]
  common[("winrust-common<br/>言語 · スタイル · レジストリ · プロセス · MFT")]
  installer -- "インストール、元の値を保存" --> shell
  installer --> apps
  reshell -- "タスクバーを復元" --> bar
  rsshell -- "デスクトップを維持、Explorer を貸し出し" --> explorer
  shell --> ui
  apps --> ui
  shell --> common
  apps --> common
```

## 数値

1 台のマシン（Windows 11、Ryzen ノート PC、NTFS SSD）での値です。桁の目安であり、ラボでの計測結果ではありません。

| 内容 | Windows | WinRust | |
|---|---|---|---|
| C: 上のどこからでもファイルを検索（rust-search と、1 つのフォルダーに対する `dir /s` の比較） | 8,340 ms | 45 ms | **185 倍速い** |
| 5,000 個の小さなファイル（約 160 MB）をコピー（独自のコピー機能と、Explorer のエンジンである IFileOperation の比較） | 16.3 s | 2.3 s | **7 倍速い** |
| 同じファイルを ZIP に圧縮（`Compress-Archive` との比較） | 48.4 s | 0.75 s | **64 倍速い** |
| 1 GB のファイルを 1 つコピー | 0.58 s | 0.60 s | 同じ |
| ファイル マネージャーの exe | 3,280 KB（explorer.exe） | 1,870 KB | 43% 小さい |
| タスク マネージャーの exe | 5,791 KB（Taskmgr.exe） | 1,718 KB | 70% 小さい |
| ファイル マネージャーの実行中のプライベート メモリ | | 6 MB | |

検索、コピー、ZIP の数値は、Obsidian デザインへの刷新より前に同じエンジンで計測したものです（コピー機能と ZIP は `cargo test -p rust-explorer --release bench -- --ignored`）。検索は約 50 MB のメモリを使う、事前に作成された MFT インデックスを読み取ります。一方、`dir` はディスクを走査します。exe のサイズは現在のビルドのものです。新しい GPU 描画バーのメモリとアイドル時の CPU 使用率は再計測中で、結果はここに掲載する予定です。

## インストール

1. [最新リリース](https://github.com/limeflash/winrust-re/releases/latest) から `WinRust.exe` をダウンロード（Windows 10/11、x64）するか、[ご自分でビルド](#ビルド)します。
2. 管理者として実行します。
3. **Express（推奨）** を選びます。検索、タスク マネージャー、バー、設定、ディスク、フォト ビューアーをインストールし、エクスプローラーはそのまま残します。**カスタム** を選ぶと、rust-explorer をシェルにするかどうかも含めて選択できます。コンポーネントは正しい順序でインストールされます。失敗したものがあっても他は止まらず、最後のページに各コンポーネントの結果が表示されます。

UAC が別の管理者のパスワードを求めた場合、ユーザーごとの設定はサインインしているユーザーに適用されます。そのユーザーを特定できない場合、インストーラーは何も変更せずに停止します。Windows 検索がない（機能を削った LTSC イメージ）場合は、エラーではなく警告になります。

**アップデート。** `WinRust-update` のスケジュール タスクが、起動時と 1 日に 1 回、このリポジトリの最新リリースを確認し、署名付きマニフェストとすべてのファイルのハッシュを検証します。インストール済みのものより古いものは拒否します。実行中のプログラムは、次に起動したときに新しいバージョンに切り替わります。ログ: `%ProgramData%\plugin-launcher\install.log`。無効にするには、タスクを無効化します。**すべて削除** で削除されます。手動で更新するには、新しい `WinRust.exe` を実行して **更新** を押します。

## 削除

- インストーラーの **すべて削除** ですべてが元に戻ります。Windows 検索、タスクバー、Explorer、サービスが戻ります。
- インストーラーを使わない場合: **設定 → アプリ → インストール済みのアプリ → WinRust → アンインストール** で同じことができます。
- コンポーネントを 1 つだけ削除: `plugin-launcher uninstall <name>`。
- **タスクバーもデスクトップもなくなった？** Ctrl+Alt+Del → タスク マネージャー → 新しいタスクの実行 → `explorer.exe` の順に実行し、インストーラーを起動して **すべて削除** を押してください。

## Windows への変更点

| コンポーネント | 変更内容 |
|---|---|
| rust-search | Windows 検索サービスを無効化し、SearchHost.exe をブロックし、タスクバーの検索ボックスを非表示にする |
| rtaskmgr | `taskmgr.exe` をこのプログラムへリダイレクト（システム ファイルには触れない）。rs-du をインストール。スピード ページのスイッチはオプトインで、アンインストール時に元に戻る |
| topbar | 標準のタスクバーを隠す。reshell、rs-du、任意の PowerShell プロファイル ブロック（`zoxide`、`rg`、`eza`、`bat`。未インストールなら何もしない）をインストール |
| rust-explorer | フォルダーはこのプログラムで開く。Explorer はシェルでなくなる（バーが失敗すると戻る）。新規インストールでは、値をバックアップできる場合に InventorySvc、lfsvc、DoSvc、svchost の分割しきい値を調整。topbar が必要 |
| rust-settings、Disk、フォト ビューアー | ファイルと、スタート メニューのショートカット。ビューアーのみ「プログラムから開く」の項目を追加 |
| debloat（コマンド ライン） | サービスとポリシー。元の値を保存し、アンインストール時に復元 |
| purge（コマンド ライン） | **取り消し不可。** 同梱アプリをすべてのユーザーとイメージから削除。先に `purge.exe` を実行（一覧表示のみ） |

元の値は `HKLM\SOFTWARE\plugin-launcher\<component>` に保存されます。システム ファイルは迂回されるだけで、削除されることはありません。

## 開発者向け

```
src/          the installer (plugin-launcher.exe): PLUGINS table, install/ (one file per component), update/, cli.rs, ui/
common/       winrust-common: languages (t!/tf!), styles and palettes, registry, processes, Settings lending, MFT reader
ui/           winrust-ui: window host, Direct2D/DirectComposition renderer, widgets, --render/--selftest/--bench
plugins/      one crate per program: topbar, rust-explorer, rs-shell, rust-settings, rtaskmgr-win32, winrust-disk, photoview,
              rust-search (own workspace), rust-term, rs-du, debloat, purge, chrome-rs (not installable yet)
ReShell/      reshell: desktop hotkeys and the bar's watchdog
scripts/      build, update one plugin, release, the README pictures
```

### ビルド

Windows x64、Rust 1.100 以降（MSVC ツールチェーン）。

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1   # plugins -> payload\ -> target\release\plugin-launcher.exe
cargo test --workspace --release                                   # and: cd plugins\rust-search; cargo test --release
```

| スクリプト | 役割 |
|---|---|
| `build-all.ps1` | すべて：プラグイン、`payload\`、それらを含むインストーラー |
| `build-plugins.ps1` | プラグインのみ、`payload\` へ出力 |
| `update-plugin.ps1 <plugin>` | インストール済みのプラグインを 1 つ再ビルドして再インストール（管理者権限を要求） |
| `user-mode.ps1`、`dev-update.ps1` | `%LOCALAPPDATA%` からシェルの各部分を Explorer の上で実行。管理者不要 |
| `readme-shots.py` | ビルド済みの exe からこのページの画像を描画 |
| `bench.ps1` | 検索とタスク マネージャーのベンチマーク |

### 実行せずにウィンドウを表示する

```powershell
target\release\rust-explorer.exe --render out.png state=images light scale=1.5
target\release\topbar.exe --render-panel out.png calendar width=1440 height=900
target\release\rtaskmgr-win32.exe --render-all shots\        # every state, dark and light, 1x and 1.5x
```

### コマンド ライン（管理者）

```
plugin-launcher list
plugin-launcher install <plugin>... --yes     (or `all`; without --yes it only prints the warnings)
plugin-launcher update <plugin>|all           (reinstall from payload\ next to the exe: the developer path)
plugin-launcher uninstall <plugin>
plugin-launcher rollback --yes                (remove everything)
plugin-launcher autoupdate                    (one update check now)
```

終了コード: 0 は成功、1 はコンポーネントの失敗、2 は引数の誤りです。言語の追加: `common/` の `t!`/`tf!` マクロと `Lang` 列挙型。プラグインの追加: `plugins/` にクレートを作成し、`payload.txt` に 1 行追加し、`src/install/<name>.rs` にインストール／アンインストールの組（先に元の値を保存）を作成し、`PLUGINS` にエントリを追加します。

## クレジット

WinRust:RE は [**WinRust**（作者: Lemxy）](https://github.com/Lemxy/WinRust) のフォークです。元の設計、インストーラー、rust-search、コピー機能、そしてシステム関連の作業の大部分はそこから、また [コントリビューター](CONTRIBUTORS.md) から来ています。この版では、`winrust-ui` 上の Obsidian デザインへの刷新と、上記の作業を追加しています。この版に関するバグや提案は [Issue](https://github.com/limeflash/winrust-re/issues) へお寄せください。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のいずれか、お好きな方でご利用いただけます。
