<p align="center"><img src="assets/logo.svg" alt="WinRust" width="120"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>The Windows shell, rebuilt in Rust.</b><br>
The taskbar, Start, the file manager, Settings, Task Manager and search as small native programs drawn on the GPU.<br>
<sub>RE edition · Obsidian design</sub></p>

<p align="center">
  <img alt="Windows 10 and 11, x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0f172a?logo=windows&logoColor=white">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024%20edition-0f172a?logo=rust&logoColor=white">
  <img alt="Direct2D and DirectComposition" src="https://img.shields.io/badge/drawn%20with-Direct2D%20%C2%B7%20DirectComposition-0f172a">
  <img alt="License MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-0f172a">
</p>

<p align="center">
  <a href="https://github.com/limeflash/winrust-re/releases/latest"><b>Download</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#a-tour">Tour</a> ·
  <a href="#how-its-built">How it's built</a> ·
  <a href="#numbers">Numbers</a> ·
  <a href="#for-developers">Developers</a>
</p>

<p align="center">English | <a href="README.ru.md">Русский</a> | <a href="README.ja.md">日本語</a> | <a href="README.pt-BR.md">Português (Brasil)</a> | <a href="README.zh.md">简体中文</a></p>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/hero-light.webp">
  <img alt="The file manager and Task Manager over the floating bar, in the Obsidian design" src="docs/screenshots/hero.webp">
</picture>

<p align="center"><sub>Every picture on this page was drawn by the programs themselves, headless, from their demo data (<code>--render</code>, <a href="scripts/readme-shots.py">scripts/readme-shots.py</a>). They follow your GitHub theme.</sub></p>

> [!WARNING]
> WinRust turns off Windows Search, hides the taskbar and can take Explorer's place as the shell. The exe is not code-signed, so SmartScreen will warn you. A restore point is made before install and every change is undone on uninstall, but try it on a spare machine or a VM first.

## What you get

| | Program | What it is | What it replaces |
|---|---|---|---|
| ▣ | **topbar** | The bar on every monitor, with Start and search, quick settings, a notification centre, the calendar, Task view and virtual desktops, jump lists, window previews, Alt+Tab and Win+X, a screenshot and screen-recording tool | The taskbar and its flyouts |
| ▤ | **rust-explorer** | A file manager with tabs, a preview pane and its own copier and ZIP engine; it also draws the desktop | File Explorer, optionally as the shell |
| ⚙ | **rust-settings** | Display, sound, power, network, Bluetooth, apps, default apps, notifications, privacy, keyboard and mouse, date and time, personalization, Windows Update | Windows Settings for those pages |
| ◔ | **rtaskmgr** | Processes, performance, app history, startup, users, details, services, plus Speed (game and work profiles) and What's slow | Task Manager (Ctrl+Shift+Esc) |
| ⌕ | **rust-search** | Search over every NTFS drive in milliseconds, Alt+Space | Windows Search |
| ▦ | **WinRust Disk** | A disk-usage map read straight from the MFT | — |
| ◐ | **Photo viewer** | A fast viewer with EXIF rotation, offered in "Open with" | — |
| ⬇ | **The installer** | One exe: Express or Custom, five languages, signed updates, one button to undo everything | — |

Also in the box: **rs-shell** (keeps the session alive when Explorer is not the shell), **reshell** (desktop hotkeys and a watchdog that brings the taskbar back if the bar dies), **rs-du** (disk cleaner with a 30-day quarantine) and, command line only, **debloat** (telemetry, Copilot, Recall, ads, reversible) and **purge** (removes bundled Store apps; irreversible, lists first). A terminal is on its way: its VT core and ConPTY layer are done and tested.

## A tour

<table>
<tr>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/explorer-light.webp"><img alt="File manager" src="docs/screenshots/explorer.webp"></picture>
<p><b>File manager.</b> Tabs, a preview pane, drives with their free space, mapped network drives. "Show in folder" from any program picks and centres the file, a refresh keeps your scroll and selection, a <code>.zip</code> opens like a folder.</p>
</td>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/taskmgr-light.webp"><img alt="Task Manager" src="docs/screenshots/taskmgr.webp"></picture>
<p><b>Task Manager.</b> Processes grouped by app with CPU, memory, disk, network and GPU, efficiency mode, end task tree; Performance, App history, Startup apps with the boot delay each one caused, Users, Details, Services.</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/settings-light.webp"><img alt="Settings, Display" src="docs/screenshots/settings.webp"></picture>
<p><b>Settings.</b> Resolution, refresh rate, scale, HDR and the arrangement of several displays by dragging; every change of mode is confirmed and goes back by itself after 15 seconds.</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/settings-network-light.webp"><img alt="Settings, Network" src="docs/screenshots/settings-network.webp"></picture>
<p><b>Network.</b> Wi-Fi on every adapter (password or 802.1X), Ethernet with its addresses, VPN and proxy, airplane mode, all through documented Win32 APIs, nothing run as a command.</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/taskmgr-speed-light.webp"><img alt="Task Manager, Speed" src="docs/screenshots/taskmgr-speed.webp"></picture>
<p><b>Speed.</b> Game and Work profiles that stop background services and start them again (while Game is on, background programs that keep a core busy get efficiency mode), clearing the standby memory, less background work, faster NTFS, an ad-blocking hosts file, VBS off for games (asks first). Every switch is opt-in and undone on uninstall.</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/disk-light.webp"><img alt="WinRust Disk" src="docs/screenshots/disk.webp"></picture>
<p><b>WinRust Disk.</b> A treemap of the whole drive in seconds, read from the MFT; delete with a check that refuses system folders.</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/photos-light.webp"><img alt="Photo viewer" src="docs/screenshots/photos.webp"></picture>
<p><b>Photo viewer.</b> Opens in about 47 ms, the picture decoding while the window is still being made; the film strip, details and "Set as wallpaper".</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/installer-light.webp"><img alt="Installer" src="docs/screenshots/installer.webp"></picture>
<p><b>Installer.</b> Pick components with a live preview of each; Express installs the safe set and leaves Explorer in place.</p>
</td>
</tr>
</table>

## Make it yours

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/bar-shapes-light.webp">
  <img alt="The bar's three shapes: Classic, Floating and Dock" src="docs/screenshots/bar-shapes.webp">
</picture>

- **Three shapes:** Classic (edge to edge), Floating (inset, rounded, with a shadow), Dock (a centred pill as wide as its buttons).
- **Light, Dark or Auto** (follows Windows), five accents (blue, teal, lilac, amber, rose) or any colour you pick, the bar's opacity, and templates that save a whole look.
- **The bar where you want it:** bottom, left or right edge; three sizes; auto-hide; buttons at the left end like Windows 10 or Start alone in the far left corner; pinned buttons reorder by dragging; a bar on every monitor, each showing that monitor's windows or all of them; Ctrl+Alt+W tiles the open windows and Ctrl+Alt+T opens the Terminal.
- **Animations** full, reduced or off. **Languages:** English, Русский, 日本語, Português (Brasil), 简体中文, switched live.

Everything is behind the gear at the left end of the bar.

## How it's built

The decisions that make WinRust what it is, and why.

1. **One drawing layer for every program.** `ui/` (`winrust-ui`) is our own: Direct2D and DirectWrite for drawing, DirectComposition for the bar and its panels, its own window frame (16 px corners, shadow, Snap layouts hit-testing), widgets (text field, list, scroll, overlay) whose logic lives in models tested without a window. No .NET, no WebView, no Electron; each app starts in tens of milliseconds.
2. **A picture you can test.** Every window can draw itself into a PNG with no window (`--render`), go through all of its states in both themes and two scales (`--render-all`), check itself against the live path (`--selftest`) and time its frames (`--bench`). The installer and the file manager run their whole message flow in unit tests against a fake backend. The pictures above come from that path.
3. **A shell without Explorer.** With rust-explorer as the shell, `rs-shell` keeps the session: the desktop, the autostart programs, the hand-over at sign-in. Some Windows pages are Store apps that only open while Explorer is the shell; for those, Explorer is *lent* for as long as the page is open, with the user's normal token, and the bar hands it the shell's "taskman" role first. Without that hand-over Windows keeps the page's window cloaked, invisible but running.
4. **Normal rights for what you start.** The bar may run elevated; what it starts gets the session's own token (a normal-rights parent process), so your apps never inherit administrator rights.
5. **Events, not polling.** The bar follows WinEvent hooks instead of listing windows on a timer; folders are watched; frames are paced by the compositor at the monitor's refresh rate and nothing is drawn while nothing changes. When Explorer is briefly there at sign-in, the bar hides its taskbars on every monitor without fighting them for the screen.
6. **Fast where it counts.** rust-search reads the NTFS Master File Table directly and keeps up through the USN change journal. The file manager has its own copier (parallel on SSDs, unbuffered for big files, sources removed only after everything arrived) and its own ZIP engine (deflate on all cores) and 7z extraction.
7. **Everything can be undone.** Each original value is saved before it is changed and put back on uninstall; a restore that fails keeps its backups for a retry instead of throwing them away; if the bar dies, reshell brings the taskbar back. Updates are a manifest signed with ed25519 plus a SHA-256 for every file, never older than what is installed.
8. **Every monitor, every DPI.** One bar per monitor, per-monitor DPI awareness (v2), desktop icons and drops on every monitor.

```mermaid
flowchart LR
  installer["plugin-launcher.exe<br/>installer · updater · undo journal"]
  subgraph shell["The shell"]
    bar["topbar<br/>bar · Start · panels"]
    rsshell["rs-shell<br/>session keeper"]
    reshell["reshell<br/>hotkeys · watchdog"]
    explorer["rust-explorer<br/>file manager · desktop"]
  end
  subgraph apps["Apps"]
    settings["rust-settings"]
    taskmgr["rtaskmgr"]
    search["rust-search<br/>rs · rs-launcher"]
    disk["WinRust Disk"]
    photos["Photo viewer"]
  end
  ui[("winrust-ui<br/>Direct2D · DirectComposition · widgets")]
  common[("winrust-common<br/>languages · styles · registry · processes · MFT")]
  installer -- "installs, saves the originals" --> shell
  installer --> apps
  reshell -- "brings the taskbar back" --> bar
  rsshell -- "keeps the desktop, lends Explorer" --> explorer
  shell --> ui
  apps --> ui
  shell --> common
  apps --> common
```

## Numbers

One machine (Windows 11, Ryzen laptop, NTFS SSD); orders of magnitude, not lab results.

| What | Windows | WinRust | |
|---|---|---|---|
| Find a file anywhere on C: (rust-search vs `dir /s` over one folder) | 8,340 ms | 45 ms | **185× faster** |
| Copy 5,000 small files, ~160 MB (own copier vs IFileOperation, Explorer's engine) | 16.3 s | 2.3 s | **7× faster** |
| Pack the same files into a ZIP (vs `Compress-Archive`) | 48.4 s | 0.75 s | **64× faster** |
| Copy one 1 GB file | 0.58 s | 0.60 s | the same |
| File manager exe | 3,280 KB (explorer.exe) | 1,870 KB | 43% smaller |
| Task Manager exe | 5,791 KB (Taskmgr.exe) | 1,718 KB | 70% smaller |
| File manager, private memory while running | | 6 MB | |

The search, copy and ZIP figures were measured with the same engines before the Obsidian redesign (`cargo test -p rust-explorer --release bench -- --ignored` for the copier and ZIP); the search reads a ready-made MFT index that costs about 50 MB of memory, while `dir` walks the disk. Exe sizes are of the current build. The memory and idle CPU of the new GPU-drawn bar are being measured again and will be published here.

## Install

1. Download `WinRust.exe` from the [latest release](https://github.com/limeflash/winrust-re/releases/latest) (Windows 10/11, x64), or [build it](#build).
2. Run it as administrator.
3. Pick **Express (recommended)**: search, Task Manager, the bar, Settings, Disk and the photo viewer, with Explorer left in place. Or **Custom** to choose, including rust-explorer as the shell. Components are installed in the right order; one that fails does not stop the others, and the last page lists each with its result.

If UAC asks for another administrator's password, the per-user settings still go to the user who is signed in; if the installer cannot tell who that is, it stops before changing anything. Windows Search missing (a stripped LTSC image) is a warning, not an error.

**Updates.** A `WinRust-update` scheduled task checks this repository's latest release at boot and once a day, verifies the signed manifest and every file's hash, and refuses anything older than what is installed. A running program switches to the new version the next time it starts. Log: `%ProgramData%\plugin-launcher\install.log`. To turn it off, disable the task; **Remove all** deletes it. To update by hand, run a newer `WinRust.exe` and press **Update**.

## Remove

- **Remove all** in the installer undoes everything: Windows Search, the taskbar, Explorer and the services come back.
- Without the installer: **Settings → Apps → Installed apps → WinRust → Uninstall** does the same.
- One component: `plugin-launcher uninstall <name>`.
- **Left without a taskbar or a desktop?** Ctrl+Alt+Del → Task Manager → Run new task → `explorer.exe`, then run the installer and press Remove all.

## What it changes in Windows

| Component | Changes |
|---|---|
| rust-search | Turns off the Windows Search service, blocks SearchHost.exe, hides the taskbar's search box |
| rtaskmgr | `taskmgr.exe` is redirected to it (the system file is untouched); installs rs-du; the Speed page's switches are opt-in and undone on uninstall |
| topbar | Hides the stock taskbar; installs reshell, rs-du and an optional PowerShell profile block (`zoxide`, `rg`, `eza`, `bat`, idle if missing) |
| rust-explorer | Folders open in it; Explorer stops being the shell (and comes back if the bar fails); on fresh installs adjusts InventorySvc, lfsvc, DoSvc and the svchost split threshold when their values can be backed up. Requires topbar |
| rust-settings, Disk, Photo viewer | Nothing but their files, a Start shortcut, and for the viewer an "Open with" entry |
| debloat (command line) | Services and policies; old values saved and restored on uninstall |
| purge (command line) | **Irreversible.** Removes the bundled apps for all users and from the image; run `purge.exe` first, it only lists |

Original values live under `HKLM\SOFTWARE\plugin-launcher\<component>`; system files are bypassed, never deleted.

## For developers

```
src/          the installer (plugin-launcher.exe): PLUGINS table, install/ (one file per component), update/, cli.rs, ui/
common/       winrust-common: languages (t!/tf!), styles and palettes, registry, processes, Settings lending, MFT reader
ui/           winrust-ui: window host, Direct2D/DirectComposition renderer, widgets, --render/--selftest/--bench
plugins/      one crate per program: topbar, rust-explorer, rs-shell, rust-settings, rtaskmgr-win32, winrust-disk, photoview,
              rust-search (own workspace), rust-term, rs-du, debloat, purge, chrome-rs (not installable yet)
ReShell/      reshell: desktop hotkeys and the bar's watchdog
scripts/      build, update one plugin, release, the README pictures
```

### Build

Windows x64, Rust 1.100+ with the MSVC toolchain.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1   # plugins -> payload\ -> target\release\plugin-launcher.exe
cargo test --workspace --release                                   # and: cd plugins\rust-search; cargo test --release
```

| Script | What it does |
|---|---|
| `build-all.ps1` | Everything: plugins, `payload\`, the installer with them inside |
| `build-plugins.ps1` | Plugins only, into `payload\` |
| `update-plugin.ps1 <plugin>` | Rebuild and reinstall one installed plugin (asks for admin) |
| `user-mode.ps1`, `dev-update.ps1` | Run the shell parts from `%LOCALAPPDATA%` on top of Explorer, no admin |
| `readme-shots.py` | Draw this page's pictures from the built exes |
| `bench.ps1` | The search and Task Manager benchmark |

### See a window without running it

```powershell
target\release\rust-explorer.exe --render out.png state=images light scale=1.5
target\release\topbar.exe --render-panel out.png calendar width=1440 height=900
target\release\rtaskmgr-win32.exe --render-all shots\        # every state, dark and light, 1x and 1.5x
```

### Command line (administrator)

```
plugin-launcher list
plugin-launcher install <plugin>... --yes     (or `all`; without --yes it only prints the warnings)
plugin-launcher update <plugin>|all           (reinstall from payload\ next to the exe: the developer path)
plugin-launcher uninstall <plugin>
plugin-launcher rollback --yes                (remove everything)
plugin-launcher autoupdate                    (one update check now)
```

Exit codes: 0 success, 1 a component failed, 2 bad arguments. Adding a language: the `t!`/`tf!` macros in `common/` and the `Lang` enum. Adding a plugin: a crate in `plugins/`, a line in `payload.txt`, `src/install/<name>.rs` with an install/uninstall pair that saves originals first, an entry in `PLUGINS`.

## Credits

WinRust:RE is a fork of [**WinRust** by Lemxy](https://github.com/Lemxy/WinRust); the original design, the installer, rust-search, the copier and most of the system work come from there and from its [contributors](CONTRIBUTORS.md). This edition adds the Obsidian redesign on `winrust-ui` and the work described above. Bugs and ideas for this edition: [issues](https://github.com/limeflash/winrust-re/issues).

## License

Either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
