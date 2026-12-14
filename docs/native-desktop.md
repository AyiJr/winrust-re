# Native desktop compatibility mode

`rs-shell --overlay` can keep the Windows Explorer desktop while running the WinRust taskbar and tools. This is an opt-in
alternative for wallpaper engines and desktop organisers that need Explorer's desktop window hierarchy. There is no switch in
the settings for it: it is one registry value.

Without it, `ReplaceExplorer=0` alone still starts the WinRust desktop (`rust-explorer --desktop`) over Explorer. The
`NativeDesktop` value suppresses both its start and its restart by the overlay's watchdog, and keeps the overlay from ending
Explorer. Desktop icons and context menus belong to Windows in this mode. The WinRust file manager and the other installed
tools stay available. If no shell Explorer is running when the overlay starts (or it is gone for 15 seconds later), the overlay
starts one, with a normal (not elevated) token.

## Enable

Run as the desktop user:

```powershell
New-Item 'HKCU:\Software\rs-shell' -Force | Out-Null
New-ItemProperty 'HKCU:\Software\rs-shell' -Name NativeDesktop -PropertyType DWord -Value 1 -Force
```

Save your work, sign out and sign back in: the value is read when the overlay starts, and changing it does not move a running
desktop from one shell to the other. `NativeDesktop=1` takes precedence over `ReplaceExplorer=1` and leaves that saved
preference as it is.

## Disable

```powershell
Remove-ItemProperty 'HKCU:\Software\rs-shell' -Name NativeDesktop -ErrorAction SilentlyContinue
```

Sign out and back in. The `ReplaceExplorer` preference applies again. `rs-shell --dry-run` prints the policy that is in force
(`desktop policy: DesktopPolicy { replace, custom_desktop }`).

## Limits

- The WinRust desktop features (its icon grid, its menu from the bar, the per-desktop wallpapers of the bar) do nothing in this
  mode: there is no WinRust desktop window for them to work on.
- This mode uses Explorer instead of implementing every third-party desktop API in rust-explorer. It does not repair
  rust-explorer's live-wallpaper hosting.
