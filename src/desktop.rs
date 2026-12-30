use crate::{
    schedule::{Action, Phase, Preferences, Schedule, time},
    signals,
};
use pulse_ui::{eframe, egui, native};
use std::{
    cell::{Cell, RefCell},
    ptr::null,
    rc::{Rc, Weak},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, POINT},
        System::{LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount64},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CALLBACK: u32 = WM_APP + 116;
const SUBCLASS: usize = 0x50415553;
const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;

pub struct Desktop {
    hwnd: HWND,
    ctx: egui::Context,
    taskbar_created: u32,
    attached: Cell<bool>,
    timer: Cell<bool>,
    active: Cell<bool>,
    show_timer: Cell<bool>,
    state: Cell<Schedule>,
}

// Windows owns no pointer to the app. Resolve each callback on our window's
// thread and keep a strong reference only while processing that message.
thread_local! {
    static OWNER: RefCell<Weak<Desktop>> = const { RefCell::new(Weak::new()) };
}

unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _: usize,
    _: usize,
) -> isize {
    let owner = OWNER.with(|slot| slot.borrow().upgrade());
    if let Some(desktop) = owner.filter(|d| d.hwnd == hwnd) {
        if msg == WM_TIMER && wp == SUBCLASS {
            desktop.tick();
            return 0;
        }
        if msg == CALLBACK {
            match lp as u32 & 0xffff {
                NIN_SELECT | KEY_SELECT | NIN_BALLOONUSERCLICK => desktop.restore(),
                WM_CONTEXTMENU => desktop.popup(wp),
                _ => {}
            }
            return 0;
        }
        if msg == desktop.taskbar_created && msg != 0 {
            desktop.active.set(false);
            desktop.install();
            if !desktop.available() {
                desktop.restore();
            }
        } else if msg == WM_NCDESTROY {
            desktop.detach();
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

fn write_text(buffer: &mut [u16], text: &str) {
    let count = buffer.len().saturating_sub(1);
    for (slot, ch) in buffer.iter_mut().take(count).zip(text.encode_utf16()) {
        *slot = ch;
    }
}

fn tip(s: Schedule) -> String {
    if s.held {
        return "Pause · On hold".to_owned();
    }
    let next = s.next().label();
    match s.phase {
        Phase::Work(left) => format!(
            "Pause · {next} break in {} min of activity",
            left.div_ceil(60)
        ),
        Phase::Waiting(_) => format!("Pause · {next} break pending · Waiting for a gap"),
        Phase::Reminder => format!("Pause · {next} break due · Click to start or snooze"),
        Phase::Snoozed(left) => format!("Pause · Snoozed for {} more min", left.div_ceil(60)),
        Phase::Break(kind, left) => format!("Pause · {} break · {} left", kind.label(), time(left)),
    }
}

impl Desktop {
    pub fn new(cc: &eframe::CreationContext<'_>, prefs: Preferences) -> Rc<Self> {
        let hwnd = native::window(cc) as HWND;
        let desktop = Rc::new(Self {
            hwnd,
            ctx: cc.egui_ctx.clone(),
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            attached: Cell::new(false),
            timer: Cell::new(false),
            active: Cell::new(false),
            show_timer: Cell::new(false),
            state: Cell::new(Schedule::new(prefs, signals::sample(hwnd))),
        });
        OWNER.with(|slot| slot.replace(Rc::downgrade(&desktop)));
        desktop.install();
        desktop
    }

    pub fn read(&self) -> Schedule {
        self.state.get()
    }

    pub fn available(&self) -> bool {
        self.active.get() && self.timer.get()
    }

    pub fn fallback(&self) {
        if !self.timer.get() {
            if unsafe { GetTickCount64() } / 1000 != self.read().sample.now {
                self.tick();
            }
            self.ctx
                .request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    pub fn take_open(&self) -> bool {
        self.show_timer.replace(false)
    }

    fn tick(&self) {
        let sample = signals::sample(self.hwnd);
        let mut next = self.read();
        let alert = next.tick(sample);
        self.update(next, alert);
    }

    pub fn act(&self, action: Action) {
        let mut next = self.read();
        next.action(action);
        self.update(next, false);
    }

    pub fn apply(&self, preferences: Preferences) {
        let current = self.read();
        let mut next = Schedule::new(preferences, current.sample);
        next.held = current.held;
        self.update(next, false);
    }

    fn update(&self, next: Schedule, alert: bool) {
        let before = self.state.replace(next);
        let cancel = before.reminder() && !next.reminder();
        if self.active.get() && (alert || cancel || tip(before) != tip(next)) {
            let mut data = self.data();
            data.uFlags = NIF_TIP | NIF_SHOWTIP;
            write_text(&mut data.szTip, &tip(next));
            if alert {
                data.uFlags |= NIF_INFO | NIF_REALTIME;
                data.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
                let length = time(next.prefs.duration(next.next()));
                let title = format!("{} break · {length}", next.next().label());
                write_text(&mut data.szInfoTitle, &title);
                write_text(
                    &mut data.szInfo,
                    "A good time to step away. Click to start a break or snooze.",
                );
            } else if cancel {
                // NIF_INFO with empty text withdraws a still-visible reminder.
                data.uFlags |= NIF_INFO;
            }
            if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } == 0 {
                self.active.set(false);
                unsafe { Shell_NotifyIconW(NIM_DELETE, &self.data()) };
                self.install();
                if !self.available() {
                    self.restore();
                }
            }
        }
        if unsafe { IsWindowVisible(self.hwnd) != 0 && IsIconic(self.hwnd) == 0 } {
            self.ctx.request_repaint();
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            ..Default::default()
        }
    }

    pub fn install(&self) {
        if self.hwnd.is_null() {
            return;
        }
        unsafe {
            if !self.attached.get() {
                if SetWindowSubclass(self.hwnd, Some(callback), SUBCLASS, 0) == 0 {
                    return;
                }
                self.attached.set(true);
            }
            // The timer is independent of egui repaint requests: minimized and
            // hidden windows still receive WM_TIMER on their UI message loop.
            if !self.timer.get() {
                self.timer
                    .set(SetTimer(self.hwnd, SUBCLASS, 1000, None) != 0);
            }
            if !self.timer.get() || self.active.get() {
                return;
            }
            let mut data = self.data();
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
            data.uCallbackMessage = CALLBACK;
            data.hIcon = LoadImageW(
                GetModuleHandleW(null()),
                1usize as _,
                IMAGE_ICON,
                GetSystemMetrics(SM_CXSMICON),
                GetSystemMetrics(SM_CYSMICON),
                LR_SHARED,
            );
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            write_text(&mut data.szTip, &tip(self.read()));
            if !data.hIcon.is_null() && Shell_NotifyIconW(NIM_ADD, &data) != 0 {
                if Shell_NotifyIconW(NIM_SETVERSION, &data) != 0 {
                    self.active.set(true);
                } else {
                    Shell_NotifyIconW(NIM_DELETE, &data);
                }
            }
        }
    }

    pub fn hide(&self) {
        if self.available() {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
    }

    fn restore(&self) {
        self.show_timer.set(true);
        unsafe {
            ShowWindow(
                self.hwnd,
                if IsIconic(self.hwnd) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(self.hwnd);
        }
        self.ctx
            .send_viewport_cmd(egui::ViewportCommand::Visible(true));
        self.ctx.request_repaint();
    }

    fn popup(&self, coords: usize) {
        let state = self.read();
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                self.restore();
                return;
            }
            let add = |id: usize, label: &str, enabled: bool| {
                let text = label.encode_utf16().chain([0]).collect::<Vec<_>>();
                AppendMenuW(
                    menu,
                    if enabled { MF_STRING } else { MF_GRAYED },
                    id,
                    text.as_ptr(),
                );
            };
            add(1, &tip(state), false);
            add(2, "Open Pause", true);
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            let resting = matches!(state.phase, Phase::Break(..));
            if resting {
                add(3, "Finish break early", !state.held);
            } else {
                add(
                    3,
                    &format!("Start {} break", state.next().label().to_lowercase()),
                    !state.held,
                );
            }
            add(
                4,
                &format!("Snooze {} min", state.prefs.snooze_minutes),
                state.can_snooze(),
            );
            add(
                5,
                if state.held {
                    "Resume timer"
                } else {
                    "Hold timer"
                },
                true,
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            add(6, "Exit Pause", true);
            let mut point = POINT {
                x: coords as i16 as i32,
                y: (coords >> 16) as i16 as i32,
            };
            if point.x == -1 && point.y == -1 {
                GetCursorPos(&mut point);
            }
            SetForegroundWindow(self.hwnd);
            let choice = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                point.x,
                point.y,
                0,
                self.hwnd,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
            match choice {
                2 => self.restore(),
                3 if resting => self.act(Action::Finish),
                3 => self.act(Action::Start(state.next())),
                4 => self.act(Action::Snooze),
                5 => self.act(Action::ToggleHold),
                6 => {
                    self.restore();
                    PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
                }
                _ => {
                    Shell_NotifyIconW(NIM_SETFOCUS, &self.data());
                }
            }
        }
    }

    fn detach(&self) {
        unsafe {
            if self.timer.replace(false) {
                KillTimer(self.hwnd, SUBCLASS);
            }
            if self.active.replace(false) {
                Shell_NotifyIconW(NIM_DELETE, &self.data());
            }
            if self.attached.replace(false) {
                RemoveWindowSubclass(self.hwnd, Some(callback), SUBCLASS);
            }
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.detach();
    }
}
