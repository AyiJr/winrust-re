<p align="center"><img src="assets/logo.svg" alt="WinRust" width="120"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>用 Rust 重建的 Windows 外壳。</b><br>
任务栏、开始菜单、文件管理器、设置、任务管理器和搜索，都是由 GPU 绘制的小型原生程序。<br>
<sub>RE 版 · Obsidian 设计</sub></p>

<p align="center">
  <img alt="适用于 Windows 10 和 11，x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0f172a?logo=windows&logoColor=white">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024%20edition-0f172a?logo=rust&logoColor=white">
  <img alt="基于 Direct2D 与 DirectComposition 绘制" src="https://img.shields.io/badge/drawn%20with-Direct2D%20%C2%B7%20DirectComposition-0f172a">
  <img alt="许可证 MIT 或 Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-0f172a">
</p>

<p align="center">
  <a href="https://github.com/limeflash/winrust-re/releases/latest"><b>下载</b></a> ·
  <a href="#安装">安装</a> ·
  <a href="#功能导览">导览</a> ·
  <a href="#架构设计">架构设计</a> ·
  <a href="#性能数据">性能数据</a> ·
  <a href="#开发者指南">开发者</a>
</p>

<p align="center"><a href="README.md">English</a> | <a href="README.ru.md">Русский</a> | <a href="README.ja.md">日本語</a> | <a href="README.pt-BR.md">Português (Brasil)</a> | 简体中文</p>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/hero-light.webp">
  <img alt="在 Obsidian 设计中，文件管理器和任务管理器叠加在浮动栏之上" src="docs/screenshots/hero.webp">
</picture>

<p align="center"><sub>本页所有图片都由程序自身以无界面方式渲染，数据来自其演示数据（<code>--render</code>、<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>）。它们会跟随你的 GitHub 主题。</sub></p>

> [!WARNING]
> WinRust 会关闭 Windows 搜索、隐藏任务栏，并可能取代资源管理器成为外壳。该 exe 没有代码签名，因此 SmartScreen 会发出警告。安装前会创建还原点，卸载时会撤销所有更改，但请先在备用机器或虚拟机中试用。

## 功能概览

| | 程序 | 简介 | 替代的内容 |
|---|---|---|---|
| ▣ | **topbar** | 每个显示器上的栏，包含开始菜单和搜索、快速设置、通知中心、日历、任务视图和虚拟桌面、跳转列表、窗口预览、Alt+Tab 和 Win+X，以及截图和屏幕录制工具 | 任务栏及其弹出菜单 |
| ▤ | **rust-explorer** | 带标签页和预览窗格的文件管理器，拥有自己的复制和 ZIP 引擎；它还负责绘制桌面 | 文件资源管理器（可选作为外壳） |
| ⚙ | **rust-settings** | 显示、声音、电源、网络、蓝牙、应用、默认应用、通知、隐私、键盘和鼠标、日期和时间、个性化、Windows 更新 | 对应页面的 Windows 设置 |
| ◔ | **rtaskmgr** | 进程、性能、应用历史记录、启动项、用户、详细信息、服务，以及加速（游戏和工作配置文件）和“什么拖慢了” | 任务管理器（Ctrl+Shift+Esc） |
| ⌕ | **rust-search** | 毫秒级搜索所有 NTFS 驱动器，Alt+Space | Windows 搜索 |
| ▦ | **WinRust Disk** | 直接从 MFT 读取的磁盘占用图 | — |
| ◐ | **照片查看器** | 快速查看器，支持 EXIF 旋转，可在“打开方式”中选择 | — |
| ⬇ | **安装程序** | 单个 exe：快速或自定义安装，五种语言，签名更新，一键撤销全部更改 | — |

此外还包括：**rs-shell**（在资源管理器不是外壳时保持会话）、**reshell**（桌面快捷键，以及在栏失效时恢复任务栏的看门狗）、**rs-du**（带 30 天隔离区的磁盘清理工具），以及仅命令行的 **debloat**（遥测、Copilot、Recall、广告，可撤销）和 **purge**（删除随附的 Store 应用；不可撤销，会先列出）。终端即将推出：其 VT 内核和 ConPTY 层已完成并通过测试。

## 功能导览

<table>
<tr>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/explorer-light.webp"><img alt="文件管理器" src="docs/screenshots/explorer.webp"></picture>
<p><b>文件管理器。</b> 标签页、预览窗格、显示可用空间的驱动器、映射的网络驱动器。任何程序中的“在文件夹中显示”都会选中并居中显示文件；刷新时保留滚动位置和选择；<code>.zip</code> 可以像文件夹一样打开。</p>
</td>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/taskmgr-light.webp"><img alt="任务管理器" src="docs/screenshots/taskmgr.webp"></picture>
<p><b>任务管理器。</b> 按应用分组显示进程，包含 CPU、内存、磁盘、网络和 GPU 占用，支持效率模式、结束任务树；另有性能、应用历史记录、启动应用（显示每个应用造成的开机延迟）、用户、详细信息和服务。</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/settings-light.webp"><img alt="设置，显示" src="docs/screenshots/settings.webp"></picture>
<p><b>设置。</b> 分辨率、刷新率、缩放、HDR，以及通过拖动排列多台显示器；每次更改显示模式都需要确认，并会在 15 秒后自动恢复。</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/settings-network-light.webp"><img alt="设置，网络" src="docs/screenshots/settings-network.webp"></picture>
<p><b>网络。</b> 所有适配器的 Wi-Fi（密码或 802.1X）、带地址信息的以太网、VPN 和代理、飞行模式，全部通过公开文档的 Win32 API 完成，不运行任何命令。</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/taskmgr-speed-light.webp"><img alt="任务管理器，加速" src="docs/screenshots/taskmgr-speed.webp"></picture>
<p><b>加速。</b> 游戏和工作两种配置文件：停止后台服务，之后再重新启动（开启游戏配置时，长期占用一个核心的后台程序会进入效率模式）；清理待机内存，减少后台工作，加快 NTFS，使用可屏蔽广告的 hosts 文件，为游戏关闭 VBS（会先询问）。每个开关都需要主动开启，并在卸载时撤销。</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/disk-light.webp"><img alt="WinRust Disk" src="docs/screenshots/disk.webp"></picture>
<p><b>WinRust Disk。</b> 几秒内生成整个驱动器的树状图，数据直接读取自 MFT；删除时会检查并拒绝删除系统文件夹。</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/photos-light.webp"><img alt="照片查看器" src="docs/screenshots/photos.webp"></picture>
<p><b>照片查看器。</b> 约 47 毫秒打开，窗口创建的同时即开始解码图片；提供胶片条、详细信息和“设为壁纸”。</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/installer-light.webp"><img alt="安装程序" src="docs/screenshots/installer.webp"></picture>
<p><b>安装程序。</b> 选择组件时可实时预览每一项；快速安装会安装安全的组合，并保留资源管理器。</p>
</td>
</tr>
</table>

## 个性化

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/bar-shapes-light.webp">
  <img alt="栏的三种形态：经典、浮动和停靠" src="docs/screenshots/bar-shapes.webp">
</picture>

- **三种形态：** 经典（边缘到边缘）、浮动（内缩、圆角、带阴影）、停靠（居中的胶囊形，宽度与按钮一致）。
- **浅色、深色或自动**（跟随 Windows），五种强调色（蓝、青绿、丁香紫、琥珀、玫瑰）或任意颜色，栏的不透明度，以及可保存整套外观的模板。
- **栏放在你想要的位置：** 下、左或右边缘；三种尺寸；自动隐藏；按钮可位于左端（如 Windows 10），或只让开始按钮位于最左角；固定的按钮可拖动重新排序；每个显示器都有一个栏，可显示该显示器的窗口或所有窗口；Ctrl+Alt+W 可平铺已打开的窗口，Ctrl+Alt+T 打开终端。
- **动画**可选完整、减少或关闭。**语言：** English、Русский、日本語、Português (Brasil)、简体中文，可实时切换。

所有设置都在栏左端的齿轮后面。

## 架构设计

决定 WinRust 面貌的关键设计及其原因。

1. **所有程序共用一个绘制层。** `ui/`（`winrust-ui`）是我们自己的：使用 Direct2D 和 DirectWrite 绘制，使用 DirectComposition 绘制栏及其面板，拥有自己的窗口框架（16 px 圆角、阴影、Snap 布局的命中测试），以及控件（文本框、列表、滚动条、覆盖层），其逻辑位于无需窗口即可测试的模型中。不使用 .NET、WebView 或 Electron；每个应用都在几十毫秒内启动。
2. **可测试的画面。** 每个窗口都可以在无窗口的情况下把自己绘制成 PNG（`--render`），遍历两种主题和两种缩放下的所有状态（`--render-all`），与实时路径比对（`--selftest`），并计时其帧（`--bench`）。安装程序和文件管理器会在针对伪造后端的单元测试中运行完整的消息流程。上面的图片都来自这一路径。
3. **不依赖资源管理器的外壳。** 以 rust-explorer 作为外壳时，`rs-shell` 负责维持会话：桌面、自启动程序、登录时的交接。部分 Windows 页面是只能在资源管理器作为外壳时才能打开的 Store 应用；对于这些页面，资源管理器会在页面打开期间被*出借*，使用用户的普通令牌运行，并且栏会先把外壳的 "taskman" 角色交给它。如果没有这次交接，Windows 会把该页面的窗口隐藏（cloaked），使其不可见但仍在运行。
4. **启动的程序使用普通权限。** 栏可以以提升权限运行；它启动的程序会获得会话自身的令牌（普通权限的父进程），因此你的应用从不会继承管理员权限。
5. **事件驱动，而非轮询。** 栏通过 WinEvent 钩子跟踪窗口变化，而不是用定时器枚举窗口；文件夹会被监视；帧率由合成器按显示器刷新率控制，画面没有变化时不做绘制。登录时资源管理器短暂出现，栏会隐藏每个显示器上的任务栏，而不与之争抢屏幕。
6. **关键处快速。** rust-search 直接读取 NTFS 主文件表，并通过 USN 变更日志保持同步。文件管理器拥有自己的复制器（SSD 上并行、大文件不使用缓冲、只有全部传输完成后才删除源文件）、自己的 ZIP 引擎（所有核心并行 deflate），以及 7z 解压。
7. **一切都可以撤销。** 每个原始值在修改前都会被保存，卸载时恢复；恢复失败时会保留备份以便重试，而不是丢弃；如果栏崩溃，reshell 会恢复任务栏。更新采用 ed25519 签名的清单，并为每个文件提供 SHA-256，且绝不会降级到比已安装版本更旧的版本。
8. **每个显示器、每种 DPI。** 每个显示器一个栏，支持按显示器的 DPI 感知（v2），桌面图标和拖放在每个显示器上都可用。

```mermaid
flowchart LR
  installer["plugin-launcher.exe<br/>安装程序 · 更新程序 · 撤销日志"]
  subgraph shell["外壳"]
    bar["topbar<br/>栏 · 开始 · 面板"]
    rsshell["rs-shell<br/>会话守护"]
    reshell["reshell<br/>快捷键 · 看门狗"]
    explorer["rust-explorer<br/>文件管理器 · 桌面"]
  end
  subgraph apps["应用"]
    settings["rust-settings"]
    taskmgr["rtaskmgr"]
    search["rust-search<br/>rs · rs-launcher"]
    disk["WinRust Disk"]
    photos["照片查看器"]
  end
  ui[("winrust-ui<br/>Direct2D · DirectComposition · 控件")]
  common[("winrust-common<br/>语言 · 样式 · 注册表 · 进程 · MFT")]
  installer -- "安装，保存原始值" --> shell
  installer --> apps
  reshell -- "恢复任务栏" --> bar
  rsshell -- "保持桌面，出借资源管理器" --> explorer
  shell --> ui
  apps --> ui
  shell --> common
  apps --> common
```

## 性能数据

测试环境为一台机器（Windows 11，Ryzen 笔记本，NTFS SSD）；数量级参考，并非实验室结果。

| 项目 | Windows | WinRust | |
|---|---|---|---|
| 在 C: 上查找文件（rust-search 与对同一文件夹执行 `dir /s` 的对比） | 8,340 ms | 45 ms | **快 185 倍** |
| 复制 5,000 个小文件，约 160 MB（自有复制器与资源管理器引擎 IFileOperation 的对比） | 16.3 s | 2.3 s | **快 7 倍** |
| 将同样的文件打包为 ZIP（与 `Compress-Archive` 对比） | 48.4 s | 0.75 s | **快 64 倍** |
| 复制一个 1 GB 文件 | 0.58 s | 0.60 s | 相同 |
| 文件管理器 exe | 3,280 KB（explorer.exe） | 1,870 KB | 小 43% |
| 任务管理器 exe | 5,791 KB（Taskmgr.exe） | 1,718 KB | 小 70% |
| 文件管理器运行时的私有内存 | | 6 MB | |

搜索、复制和 ZIP 的数据是在 Obsidian 重新设计之前，使用相同引擎测得的（复制器和 ZIP 使用 `cargo test -p rust-explorer --release bench -- --ignored`）；搜索读取的是一个现成的 MFT 索引，约占用 50 MB 内存，而 `dir` 是遍历磁盘。exe 大小为当前版本。新的 GPU 绘制栏的内存和空闲 CPU 占用正在重新测量，测得后将发布在此处。

## 安装

1. 从[最新发布版本](https://github.com/limeflash/winrust-re/releases/latest)下载 `WinRust.exe`（Windows 10/11，x64），或[自行构建](#构建)。
2. 以管理员身份运行。
3. 选择**快速（推荐）**：搜索、任务管理器、栏、设置、磁盘和照片查看器，并保留资源管理器。或选择**自定义**，自行挑选组件，包括将 rust-explorer 作为外壳。组件会按正确的顺序安装；某一项失败不会影响其他项，最后一页会列出每项的结果。

如果 UAC 要求输入其他管理员的密码，各用户的设置仍会应用到当前登录的用户；如果安装程序无法确定该用户，它会在更改任何内容之前停止。缺少 Windows 搜索（精简版 LTSC 镜像）只会显示警告，而不会报错。

**更新。** 计划任务 `WinRust-update` 会在开机时以及每天检查一次本仓库的最新发布版本，验证签名清单和每个文件的哈希值，并拒绝任何比已安装版本更旧的内容。正在运行的程序会在下次启动时切换到新版本。日志：`%ProgramData%\plugin-launcher\install.log`。如需关闭，请禁用该任务；**全部删除**会将其删除。如需手动更新，请运行较新的 `WinRust.exe` 并点击**更新**。

## 卸载

- 安装程序中的**全部删除**会撤销所有更改：Windows 搜索、任务栏、资源管理器和服务都会恢复。
- 不使用安装程序时：**设置 → 应用 → 已安装的应用 → WinRust → 卸载** 可以达到同样效果。
- 仅卸载一个组件：`plugin-launcher uninstall <name>`。
- **没有任务栏或桌面了？** 按 Ctrl+Alt+Del → 任务管理器 → 运行新任务 → `explorer.exe`，然后运行安装程序并点击**全部删除**。

## 对 Windows 的更改

| 组件 | 更改内容 |
|---|---|
| rust-search | 关闭 Windows 搜索服务，阻止 SearchHost.exe，隐藏任务栏的搜索框 |
| rtaskmgr | `taskmgr.exe` 被重定向到该程序（系统文件未改动）；安装 rs-du；加速页面的开关需主动开启，并在卸载时撤销 |
| topbar | 隐藏系统任务栏；安装 reshell、rs-du，以及可选的 PowerShell 配置文件代码块（`zoxide`、`rg`、`eza`、`bat`，缺失时不生效） |
| rust-explorer | 文件夹会在其中打开；资源管理器不再作为外壳（如果栏失败则恢复）；全新安装时，若能备份其值，则调整 InventorySvc、lfsvc、DoSvc 以及 svchost 拆分阈值。需要 topbar |
| rust-settings、Disk、照片查看器 | 仅其文件、一个开始菜单快捷方式，以及查看器的一个“打开方式”条目 |
| debloat（命令行） | 服务与策略；原始值会被保存，并在卸载时恢复 |
| purge（命令行） | **不可撤销。** 删除所有用户及镜像中随附的应用；请先运行 `purge.exe`，它只会列出 |

原始值保存在 `HKLM\SOFTWARE\plugin-launcher\<component>` 下；系统文件会被绕过，从不删除。

## 开发者指南

```
src/          the installer (plugin-launcher.exe): PLUGINS table, install/ (one file per component), update/, cli.rs, ui/
common/       winrust-common: languages (t!/tf!), styles and palettes, registry, processes, Settings lending, MFT reader
ui/           winrust-ui: window host, Direct2D/DirectComposition renderer, widgets, --render/--selftest/--bench
plugins/      one crate per program: topbar, rust-explorer, rs-shell, rust-settings, rtaskmgr-win32, winrust-disk, photoview,
              rust-search (own workspace), rust-term, rs-du, debloat, purge, chrome-rs (not installable yet)
ReShell/      reshell: desktop hotkeys and the bar's watchdog
scripts/      build, update one plugin, release, the README pictures
```

### 构建

Windows x64，Rust 1.100+，使用 MSVC 工具链。

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1   # plugins -> payload\ -> target\release\plugin-launcher.exe
cargo test --workspace --release                                   # and: cd plugins\rust-search; cargo test --release
```

| 脚本 | 作用 |
|---|---|
| `build-all.ps1` | 全部：插件、`payload\`，以及打包在其中的安装程序 |
| `build-plugins.ps1` | 仅插件，输出到 `payload\` |
| `update-plugin.ps1 <plugin>` | 重新构建并重新安装一个已安装的插件（需要管理员） |
| `user-mode.ps1`、`dev-update.ps1` | 在资源管理器之上，从 `%LOCALAPPDATA%` 运行外壳组件，无需管理员 |
| `readme-shots.py` | 用已构建的 exe 绘制本页的图片 |
| `bench.ps1` | 搜索和任务管理器基准测试 |

### 不运行即可查看窗口

```powershell
target\release\rust-explorer.exe --render out.png state=images light scale=1.5
target\release\topbar.exe --render-panel out.png calendar width=1440 height=900
target\release\rtaskmgr-win32.exe --render-all shots\        # every state, dark and light, 1x and 1.5x
```

### 命令行（管理员）

```
plugin-launcher list
plugin-launcher install <plugin>... --yes     (or `all`; without --yes it only prints the warnings)
plugin-launcher update <plugin>|all           (reinstall from payload\ next to the exe: the developer path)
plugin-launcher uninstall <plugin>
plugin-launcher rollback --yes                (remove everything)
plugin-launcher autoupdate                    (one update check now)
```

退出代码：0 表示成功，1 表示某个组件失败，2 表示参数错误。添加语言：使用 `common/` 中的 `t!`/`tf!` 宏和 `Lang` 枚举。添加插件：在 `plugins/` 中新建 crate，在 `payload.txt` 中添加一行，创建 `src/install/<name>.rs`（包含先保存原始值的安装/卸载函数对），并在 `PLUGINS` 中添加一项。

## 致谢

WinRust:RE 是 [Lemxy 的 **WinRust**](https://github.com/Lemxy/WinRust) 的分支；原始设计、安装程序、rust-search、复制器以及大部分系统相关工作都来自原项目及其[贡献者](CONTRIBUTORS.md)。本版本在 `winrust-ui` 上加入了 Obsidian 重新设计，并包含上述工作。本版本的问题与建议请提交到 [issues](https://github.com/limeflash/winrust-re/issues)。

## 许可证

可任选 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 之一。
