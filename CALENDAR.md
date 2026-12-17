# Native calendar development (WinRust RE 0.8.9)

The existing notification centre, month grid and local reminders remain in Topbar. The iCal agenda is an additional card between the month and reminders. **Manage** opens Calendar settings. No subscription is needed for the Manage button or reminders to appear.

## Build and setup on Windows

Use a clean checkout of this source (root Cargo.toml must say `version = "0.8.9"`); do not copy it over a v0.8.6 checkout. Use PowerShell and a Rust compiler meeting the workspace's `rust-version`.

For a fast UI-only test from the repository root:

```powershell
cargo build --release -p topbar
cargo test -p topbar
```

For calendar-only or full builds:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-calendar.ps1
# Or build everything (also calls build-calendar.ps1):
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```

For the initial backend setup or upgrading its executables, run the following as the intended user, in a **non-elevated** PowerShell, with Calendar settings closed:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\setup-calendar.ps1
```

The setup copies the two executables to the current user's LocalAppData and registers two limited-user scheduled tasks. Existing DPAPI account files and broker ID are not replaced; an existing disabled sync task stays disabled. Setup is separate from the elevated launcher, and the launcher does not automatically install the calendar binaries. Do not run the upstream auto-update while testing a development build.

To test the new popup, stop the old Topbar and launch the newly built `target\release\topbar.exe`. If the old installed process is elevated, stop it from elevated PowerShell; verify the running process's path and start time. Avoid starting multiple shell instances. The calendar broker is an on-demand task, so it does not need to remain running while idle.

## Validation checklist

- The launcher manifest is 0.8.9, and the running Topbar is the binary from this checkout.
- Notification centre, month navigation and selected-day local reminders are still present.
- Add, edit and delete a local test reminder; verify that reminder notifications work.
- The separate iCal agenda shows selected-day events, marks event dates and scrolls through more than two occurrences.
- Manage opens Calendar settings with existing subscriptions; test refresh, Sync now and automatic sync.
- Confirm both calendar executables are produced by the full build.
- Test at small screen heights and with display scaling.

```powershell
cargo test --manifest-path tools/calendar/calendar-backend/Cargo.toml --locked
cargo test --manifest-path tools/calendar/calendar-sync/Cargo.toml --locked
```

Known limitations: automatic iCal normalization retains the original `Asia/Jakarta` timezone; international timezone selection and automatic installation/uninstallation via the launcher are not implemented here. Keep private iCal URLs out of screenshots, logs and Git commits. Windows builds and UI testing are required before merging.
