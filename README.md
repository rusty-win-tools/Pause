<p align="center"><img src="docs/images/banner.svg" width="100%" alt="Rusty Pause: Schedule rest reminders around natural breaks"></p>
<h1 align="center"><img src="docs/images/icon.svg" width="40" height="40" align="middle" alt=""> Rusty Pause</h1>
<p align="center">
  <a href="https://github.com/rusty-win-tools/Pause/actions/workflows/windows.yml"><img src="https://github.com/rusty-win-tools/Pause/actions/workflows/windows.yml/badge.svg?branch=main" alt="Windows CI and release"></a>
  <a href="https://github.com/rusty-win-tools/Pause/actions/workflows/security.yml"><img src="https://github.com/rusty-win-tools/Pause/actions/workflows/security.yml/badge.svg?branch=main" alt="Repository security"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>
<p align="center"><a href="#windows-downloads">Install</a> &middot; <a href="#use-the-timer">Use the timer</a> &middot; <a href="#privacy-and-limitations">Privacy</a> &middot; <a href="#build-and-test">Build</a> &middot; <a href="https://github.com/rusty-win-tools/Pause/blob/main/docs/images/icon.ico?raw=true">Windows icon</a></p>

Pause counts active time and looks for a gap in input before suggesting a short or long break. It does not lock your screen, block input or force a break.

## Windows downloads

Choose the download that matches **Settings > System > About > System type**. No GitHub account is required.

| Your PC | Installer | Portable |
| --- | --- | --- |
| Intel or AMD (x64) | [Install x64](https://github.com/rusty-win-tools/Pause/releases/latest/download/Pause-windows-x64.msi) | [x64 ZIP](https://github.com/rusty-win-tools/Pause/releases/latest/download/Pause-windows-x64.zip) |
| Windows on Arm (ARM64) | [Install ARM64](https://github.com/rusty-win-tools/Pause/releases/latest/download/Pause-windows-arm64.msi) | [ARM64 ZIP](https://github.com/rusty-win-tools/Pause/releases/latest/download/Pause-windows-arm64.zip) |

- **Installer:** Close the app before updating. Run the MSI, then open **Rusty Pause** from Start. It installs for your account only. Uninstall in **Settings > Apps** without removing your data or portable copies.
- **Portable:** Extract the **entire ZIP** into a new folder and run `Pause.exe`. Keep `rusty-pause-engine.exe`, the runtime, resources and subfolders together.

Both formats contain the WinUI 3 app, its local Rust engine, .NET and the Windows App SDK.
`Pause.exe` alone is not a portable copy. To check the download in PowerShell, run
`Get-FileHash .\Pause-windows-x64.msi -Algorithm SHA256`, replacing the filename with your MSI or ZIP.
Compare the hash with the entry in [SHA256SUMS.txt](https://github.com/rusty-win-tools/Pause/releases/latest/download/SHA256SUMS.txt) from the same release.

## Use the timer

Extract the ZIP and run `Pause.exe`. The initial schedule is 20 minutes of activity, a 40-second short break and a 5-minute long break in place of every fourth short break. **Schedule** lets you change these values, the input gap, maximum fallback wait and snooze length. Drag sliders or select their numbers to type. **Save & restart** starts a new cycle, ending any in-progress break but preserving a manual hold. **Use defaults** only edits the draft.

- **Start** begins the suggested break immediately. **Long instead** starts a full rest and resets the cycle on completion. Breaks count down automatically; **Finish break early** also counts the break.
- **Snooze** is available while a reminder is pending or due. When it expires, Pause looks for a suitable gap again.
- **Hold** freezes the current timer and silences reminders until **Resume**. A reminder already shown stays due without another alert.
- **Hide to tray** keeps the native timer running. Click the icon or a reminder to open the timer. Right-click for start/finish, snooze, hold/resume and exit. Look under the taskbar overflow arrow if necessary. Closing the window or choosing **Exit Pause** stops the app.

| Shortcut in Pause | Action |
| --- | --- |
| Ctrl+Space | Hold or resume |
| Ctrl+1 / Ctrl+2 | Timer / Schedule |
| Ctrl+S on Schedule | Save and restart the cycle |
| Ctrl+H / Ctrl+B | Hide to tray / toggle the sidebar |

## When a reminder appears

Pause samples elapsed time since Windows last saw session input about once a second. Work counts while that time is shorter than the configured input gap. At the end of an interval it waits for a gap (initially 6 seconds) or the fallback deadline (initially 3 minutes of available time). Set fallback to **0** to wait indefinitely for a gap.

Full-screen windows, presentation mode, Windows busy/quiet state and an away session block new reminders. A fallback deadline does not override those conditions. Activity can still count in a full-screen app. If input or foreground detection is unavailable, Pause defers rather than guessing. The timer displays the latest signals.

Continuous time away long enough for the upcoming break counts automatically, even if the reminder was already shown. A long absence resets the cycle. The same idle spell cannot repeatedly earn short breaks. A gap in timer delivery long enough for a break, including sleep, is treated as absence rather than missed work to replay. No new alerts are issued for a due break unless you snooze it.

The tray tooltip and timer show the current state. The reminder uses a quiet Windows notification via `Shell_NotifyIconW`. Windows controls visibility, sound policies, grouping and suppression; a banner is not guaranteed. Pause does not bypass Do Not Disturb. If registration fails, keep the window visible and use **Retry**. Pause attempts to restore the icon when the taskbar is recreated.

## Privacy and limitations

Pause uses `GetLastInputInfo`, system uptime, `SHQueryUserNotificationState` and the foreground window’s bounds against its monitor. It does not record keystrokes, mouse positions, window titles, app names or screen contents. No activity history is written or sent anywhere. Reading, watching video, using a gamepad or working in a remote session may look like inactivity. Window coverage is a heuristic: borderless windows may count as full screen, and a presentation on a different monitor may go undetected. Use Hold when interruptions would be unwelcome.

Schedule preferences survive a restart in `%LOCALAPPDATA%\Rusty\Pause.WinUI\schedule.json`; appearance, optional update settings and results, and a session lock share that directory. A bad schedule uses defaults with a warning until explicitly replaced. Countdown, hold, snooze and cycle progress are session-only. There is no startup registration, service or global shortcut.

## App updates

**App updates > Check for updates** compares this copy with the latest stable release on GitHub.
Turn on **Check automatically** for daily checks while the app is open and an in-app notice for each new version.
Checks are optional and off by default. They request only this app's public release address, never upload
your files or install anything. Check preferences and results are saved locally.

## Worksets and offline guide

Open **Worksets** from the sidebar or press **Ctrl+Alt+J**. Search page names,
saved worksets and the built-in guide. Press Enter to open the first matching page.
Choose **Build**, add pages in the order you use them, rearrange the steps and
save a named workset. Reopen it under **Saved** and choose a step to go there.
Press **Ctrl+Alt+J** again to pick up at the next step. A step changes the view;
it never automatically runs a command. Up to 24 worksets are stored locally in
`worksets.txt` alongside appearance settings.

## WinUI 3 and local builds

The Windows downloads use WinUI 3 and a local Rust engine. Settings and
Worksets live in `%LOCALAPPDATA%\Rusty\Pause.WinUI`, separate from the classic app.

For a framework-dependent build, use the .NET 10 SDK, Windows App Runtime 2, stable Rust
for MSVC, Visual C++ tools and the Windows SDK:

```powershell
dotnet build .\winui\RustyPause.csproj -c Release -r win-x64 -p:Platform=x64
cargo test --locked --release --manifest-path .\winui\engine\Cargo.toml
```

Open `Pause.exe` in the build output. Keep `rusty-pause-engine.exe` and
the other output files beside it. Press **Ctrl+Alt+J** for Worksets and help.

For a self-contained build, run `.\release.ps1` from the repository root.
It checks the Rust engine, publishes the WinUI project and verifies the ZIP
under `dist`. The root Cargo project also contains the classic interface.
GitHub Actions builds x64 and ARM64, checks the installers against the ZIPs,
and publishes both formats and checksums only for the PR merge at the tip of `main`.

## Build and test

Build on Windows 10/11 with stable Rust (MSVC), Visual C++ build tools and the Windows SDK resource compiler. The native app uses the vendored `pulse_ui`/eframe, `windows-sys` and Serde.

```powershell
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
.\release.ps1
```

The release script targets native x64 or ARM64 by default. Tests feed simulated clock, activity and display data into the scheduler and signal calculations. They do not inspect a real desktop or post notifications.

### Build the Windows installer

From the repository root in PowerShell 7.3 or later, with the .NET 10 SDK:

```powershell
.\release.ps1 -Architecture x64
.\installer\build.ps1 -Architecture x64
```

Use `arm64` in both commands for Windows on Arm. The installer script restores WiX 5.0.2
in a temporary folder and checks every installed file against the ZIP before writing
the MSI to `dist`.
