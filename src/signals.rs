use crate::schedule::{Guard, Sample};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{Dwm::*, Gdi::*},
    System::SystemInformation::GetTickCount64,
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

fn covers(window: RECT, monitor: RECT) -> bool {
    window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

fn fullscreen(own: HWND) -> Option<bool> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() {
            return None;
        }
        if window == own
            || window == GetDesktopWindow()
            || window == GetShellWindow()
            || IsIconic(window) != 0
            || IsWindowVisible(window) == 0
        {
            return Some(false);
        }
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let mut rect = RECT::default();
        if DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        ) < 0
            && GetWindowRect(window, &mut rect) == 0
        {
            return None;
        }
        Some(covers(rect, info.rcMonitor))
    }
}

fn guard(own: HWND) -> Guard {
    let mut state = 0;
    if unsafe { SHQueryUserNotificationState(&mut state) } < 0 {
        return Guard::Unknown;
    }
    match state {
        QUNS_NOT_PRESENT => Guard::Away,
        QUNS_PRESENTATION_MODE => Guard::Presenting,
        QUNS_RUNNING_D3D_FULL_SCREEN => Guard::Fullscreen,
        _ => match fullscreen(own) {
            Some(true) => Guard::Fullscreen,
            None => Guard::Unknown,
            Some(false) if matches!(state, QUNS_BUSY | QUNS_QUIET_TIME) => Guard::Quiet,
            Some(false) => Guard::Clear,
        },
    }
}

fn idle_seconds(now: u64, last_input: u32) -> u64 {
    // LASTINPUTINFO reports only the low 32 bits of the uptime in milliseconds.
    u64::from((now as u32).wrapping_sub(last_input)) / 1000
}

pub fn sample(own: HWND) -> Sample {
    let mut input = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let ok = unsafe { GetLastInputInfo(&mut input) } != 0;
    let now = unsafe { GetTickCount64() };
    Sample {
        now: now / 1000,
        idle: ok.then(|| idle_seconds(now, input.dwTime)),
        guard: if ok { guard(own) } else { Guard::Unknown },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uptime_rollover_is_not_mistaken_for_a_long_absence() {
        assert_eq!(idle_seconds((1u64 << 32) + 2_500, u32::MAX - 999), 3);
    }

    #[test]
    fn distinguishes_full_screen_from_a_maximized_work_area_on_an_offset_monitor() {
        let monitor = RECT {
            left: -1920,
            top: 80,
            right: 0,
            bottom: 1160,
        };
        assert!(covers(monitor, monitor));
        assert!(!covers(
            RECT {
                bottom: 1120,
                ..monitor
            },
            monitor
        ));
        assert!(!covers(
            RECT {
                left: 0,
                right: 1920,
                ..monitor
            },
            monitor
        ));
    }
}
