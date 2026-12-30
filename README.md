![Rusty Pause](docs/images/banner.svg)

# Pause

[Download the latest Windows release](https://github.com/rusty-win-tools/Pause/releases/latest)

Pause counts active time and looks for a gap in input before suggesting a short or long break. It does not lock your screen, block input or force a break.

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

Only schedule preferences survive a restart in `%LOCALAPPDATA%\Pause\schedule.json`; appearance and a session lock share that directory. A bad schedule uses defaults with a warning until explicitly replaced. Countdown, hold, snooze and cycle progress are session-only. There is no startup registration, service or global shortcut.

## Build and test

Build on Windows 10/11 with stable Rust (MSVC), Visual C++ build tools and the Windows SDK resource compiler. The native app uses the vendored `pulse_ui`/eframe, `windows-sys` and Serde.

```powershell
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
.\release.ps1
```

The release script targets native x64 or ARM64 by default. Tests feed simulated clock, activity and display data into the scheduler and signal calculations. They do not inspect a real desktop or post notifications.
