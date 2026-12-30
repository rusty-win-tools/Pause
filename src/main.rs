#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop;
mod schedule;
mod signals;

use desktop::Desktop;
use pulse_ui::{self as pulse, Shell, eframe, egui::*};
use schedule::{Action, Guard, Kind, Phase, Preferences, Schedule, time};
use std::{ops::RangeInclusive, rc::Rc};

fn main() {
    pulse::run("Pause", App::new);
}

struct App {
    shell: Shell,
    desktop: Rc<Desktop>,
    page: usize,
    draft: Preferences,
    warning: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, shell: Shell) -> Self {
        let loaded = Preferences::load(&shell.dir.join("schedule.json"));
        let warning = loaded.as_ref().err().map(|e| format!(
            "Using defaults. Could not load schedule.json: {e} Save a schedule to replace the file."
        ));
        let prefs = loaded.unwrap_or_default();
        Self {
            shell,
            desktop: Desktop::new(cc, prefs),
            page: 0,
            draft: prefs,
            warning,
        }
    }

    fn dirty(&self) -> bool {
        self.draft != self.desktop.read().prefs || self.warning.is_some()
    }

    fn save(&mut self) {
        if !self.dirty() {
            return;
        }
        match self.draft.save(&self.shell.dir.join("schedule.json")) {
            Ok(()) => {
                self.desktop.apply(self.draft);
                self.warning = None;
                self.shell.notice("Schedule saved. Started a fresh cycle.");
                self.page = 0;
            }
            Err(e) => self.warning = Some(format!("Schedule not saved: {e}")),
        }
    }

    fn controls(&mut self, ctx: &Context) {
        if self.desktop.take_open() {
            self.page = 0;
        }
        let ctrl = |key| ctx.input_mut(|input| input.consume_key(Modifiers::CTRL, key));
        if ctrl(Key::Space) {
            self.desktop.act(Action::ToggleHold);
        } else if ctrl(Key::H) {
            self.desktop.hide();
        } else if ctrl(Key::Num1) {
            self.page = 0;
        } else if ctrl(Key::Num2) {
            self.page = 1;
        } else if self.page == 1 && ctrl(Key::S) && self.draft.validate().is_ok() {
            self.save();
        }
    }

    fn timer(&mut self, ui: &mut Ui) {
        let t = self.shell.t;
        pulse::header(ui, "Break timer", |ui| {
            if ui
                .add_enabled(self.desktop.available(), Button::new("Hide to tray"))
                .on_hover_text("Keep time without the window   ·   Ctrl+H")
                .clicked()
            {
                self.desktop.hide();
            }
            if ui
                .button(if self.desktop.read().held {
                    "Resume"
                } else {
                    "Hold"
                })
                .on_hover_text("Freeze or resume the timer   ·   Ctrl+Space")
                .clicked()
            {
                self.desktop.act(Action::ToggleHold);
            }
        });
        let s = self.desktop.read();
        let prefs = s.prefs;
        let kind = s.next();
        let duration = prefs.duration(kind);
        let (label, value, caption, progress) = match s.phase {
            Phase::Work(left) => (
                format!("{} break ahead", kind.label()),
                left,
                "Active time remaining",
                1. - left as f32 / prefs.work() as f32,
            ),
            Phase::Waiting(_) => ("Waiting for a pause".into(), duration, "Planned break", 1.),
            Phase::Reminder => (
                format!("{} break ready", kind.label()),
                duration,
                "Suggested break",
                1.,
            ),
            Phase::Snoozed(left) => (
                "Snoozed".into(),
                left,
                "Until we look for a gap",
                1. - left as f32 / (prefs.snooze_minutes * 60) as f32,
            ),
            Phase::Break(current, left) => (
                format!("{} break in progress", current.label()),
                left,
                "Break time left",
                1. - left as f32 / prefs.duration(current) as f32,
            ),
        };
        let color = if s.held {
            t.sub
        } else if s.reminder() {
            t.warning
        } else {
            t.accent
        };
        ScrollArea::vertical().id_salt("timer").auto_shrink([false, false]).show(ui, |ui| {
            pulse::panel(ui, t, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(pulse::section(label));
                    if s.held {
                        pulse::badge(ui, t, "On hold");
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(time(value)).font(pulse::bold(56.)).color(color));
                    ui.label(pulse::small(t, caption));
                });
                pulse::meter(ui, t, progress, color);
                ui.label(guidance(s));
                ui.horizontal_wrapped(|ui| {
                    if s.held {
                        if pulse::primary(ui, t, "Resume timer").clicked() {
                            self.desktop.act(Action::ToggleHold);
                        }
                    } else if matches!(s.phase, Phase::Break(..)) {
                        if ui.button("Finish break early").clicked() {
                            self.desktop.act(Action::Finish);
                        }
                    } else {
                        let start = format!("Start {} break  ·  {}", kind.label().to_lowercase(), time(duration));
                        if pulse::primary(ui, t, &start).clicked() {
                            self.desktop.act(Action::Start(kind));
                        }
                        if s.can_snooze() && ui.button(format!("Snooze {} min", prefs.snooze_minutes)).clicked() {
                            self.desktop.act(Action::Snooze);
                        }
                        if kind == Kind::Short && ui.button("Long instead").clicked() {
                            self.desktop.act(Action::Start(Kind::Long));
                        }
                    }
                });
            });
            pulse::panel(ui, t, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(pulse::section("This cycle"));
                    ui.label(pulse::small(t, format!("{} of {} breaks complete", s.completed, prefs.long_every)));
                });
                rhythm(ui, t, s);
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} min active  /  {} s short  /  {} min long",
                        prefs.work_minutes, prefs.short_seconds, prefs.long_minutes));
                    if ui.button("Edit schedule").clicked() {
                        self.page = 1;
                    }
                });
                if let Some(kind) = s.last_idle_break {
                    ui.label(pulse::small(t, format!("Counted time away as a {} break.", kind.label().to_lowercase())));
                }
            });
            pulse::panel(ui, t, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(pulse::section("Signals"));
                    let input = match s.sample.idle {
                        Some(0) => "Input now".to_owned(),
                        Some(idle) => format!("No input for {}", time(idle)),
                        None => "Input unavailable".to_owned(),
                    };
                    pulse::badge(ui, t, &input);
                    pulse::badge(ui, t, s.sample.guard.label());
                });
                ui.label(pulse::small(t, "Only elapsed input time, Windows notification state and foreground window bounds are used. No keys, titles or screenshots are collected."));
            });
            ui.label(pulse::small(t, "Hide to tray keeps the timer running. Right-click the icon for controls. Closing Pause stops reminders."));
        });
    }

    fn schedule(&mut self, ui: &mut Ui) {
        let t = self.shell.t;
        pulse::header(ui, "Schedule", |ui| {
            ui.add_enabled_ui(self.dirty() && self.draft.validate().is_ok(), |ui| {
                if pulse::primary(ui, t, "Save & restart")
                    .on_hover_text("Ctrl+S")
                    .clicked()
                {
                    self.save();
                }
            });
            if ui.button("Undo edits").clicked() {
                self.draft = self.desktop.read().prefs;
            }
        });
        ui.label(pulse::small(t, "Saving restarts this cycle, including any break in progress. A manual hold stays in place."));
        if let Err(e) = self.draft.validate() {
            ui.colored_label(t.warning, e);
        }
        if self.desktop.read().reminder() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(t.warning, "A break is ready.");
                if ui.button("View reminder").clicked() {
                    self.page = 0;
                }
            });
        }
        ScrollArea::vertical().id_salt("schedule").auto_shrink([false, false]).show(ui, |ui| {
            let p = &mut self.draft;
            pulse::panel(ui, t, |ui| {
                ui.label(pulse::section("Break rhythm"));
                setting(ui, "Work between breaks", &mut p.work_minutes, 1..=120, " min");
                setting(ui, "Short break", &mut p.short_seconds, 15..=300, " s");
                setting(ui, "Long break", &mut p.long_minutes, 1..=30, " min");
                setting(ui, "Long break every", &mut p.long_every, 2..=12, " breaks");
                ui.label(pulse::small(t, format!("{} short breaks, then one long break. Time away can satisfy a break automatically.", p.long_every - 1)));
            });
            pulse::panel(ui, t, |ui| {
                ui.label(pulse::section("When to remind"));
                setting(ui, "Natural input gap", &mut p.quiet_seconds, 2..=30, " s");
                setting(ui, "Fallback after", &mut p.max_wait_minutes, 0..=30, " min");
                setting(ui, "Snooze for", &mut p.snooze_minutes, 1..=60, " min");
                ui.label(pulse::small(t, "At zero, wait indefinitely for a gap. Full-screen, presentation, away and quiet states always block new reminders."));
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Use defaults").clicked() {
                    self.draft = Preferences::default();
                }
                ui.label(pulse::small(t, "Drag a slider or click its number to type a value."));
            });
        });
    }
}

fn setting(ui: &mut Ui, name: &str, value: &mut u32, range: RangeInclusive<u32>, units: &str) {
    ui.horizontal(|ui| {
        let w = (ui.available_width() * 0.38).min(285.);
        ui.add_sized([w, 34.], Label::new(name).halign(Align::Min));
        ui.spacing_mut().slider_width = (ui.available_width() - 135.).clamp(110., 365.);
        ui.add(Slider::new(value, range).suffix(units));
    });
}

fn rhythm(ui: &mut Ui, t: pulse::Palette, state: Schedule) {
    let count = state.prefs.long_every;
    let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
    let segment = (strip.width() + 5.) / count as f32;
    for i in 0..count {
        let rect = Rect::from_min_size(
            strip.left_top() + vec2(i as f32 * segment, 0.),
            vec2(segment - 5., 30.),
        );
        let fill = if i < state.completed {
            t.accent
        } else if i == state.completed {
            t.hover
        } else {
            t.surface
        };
        ui.painter().rect_filled(rect, 6, fill);
        if i == state.completed {
            ui.painter()
                .rect_stroke(rect, 6, Stroke::new(1_f32, t.accent), StrokeKind::Inside);
        }
        let text = if i + 1 == count {
            "Long"
        } else if rect.width() > 48. {
            "Short"
        } else {
            "S"
        };
        let color = if i < state.completed {
            t.contrast
        } else {
            t.ink
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            pulse::bold(13.),
            color,
        );
    }
}

fn guidance(s: Schedule) -> String {
    if s.held {
        return "The countdown is frozen and reminders are off until you resume.".into();
    }
    if matches!(s.phase, Phase::Break(..)) {
        return "Step away for a moment. A new work interval will start automatically.".into();
    }
    if s.reminder() {
        return "Take a break now or snooze. A full break away from input also counts.".into();
    }
    if s.sample.guard != Guard::Clear {
        return format!(
            "{} · New reminders are deferred until Windows is available.",
            s.sample.guard.label()
        );
    }
    match s.phase {
        Phase::Work(_)
            if s.sample
                .idle
                .is_some_and(|n| n >= u64::from(s.prefs.quiet_seconds)) =>
        {
            "Work time is paused. Staying away for a full break counts automatically.".into()
        }
        Phase::Work(_) => format!(
            "At the end of the interval, look for a {}-second gap in input.",
            s.prefs.quiet_seconds
        ),
        Phase::Waiting(waited) => {
            let limit = u64::from(s.prefs.max_wait_minutes) * 60;
            if limit == 0 {
                format!(
                    "Waiting for {} seconds without input. No fallback deadline.",
                    s.prefs.quiet_seconds
                )
            } else {
                format!(
                    "Waiting for {} seconds without input. Fallback in {} of available time.",
                    s.prefs.quiet_seconds,
                    time(limit.saturating_sub(waited))
                )
            }
        }
        Phase::Snoozed(_) => "After snoozing, reminders still wait for a good moment.".into(),
        _ => unreachable!(),
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.desktop.fallback();
        self.controls(ctx);
        self.shell.nav(
            ctx,
            &mut self.page,
            &[("\u{e916}", "Break timer"), ("\u{e787}", "Schedule")],
            "Ctrl+Space   Hold\nCtrl+H   Hide to tray\nCtrl+S   Save schedule",
        );
        let t = self.shell.t;
        pulse::body(t).show(ctx, |ui| {
            if !self.desktop.available() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        t.warning,
                        "Tray timer unavailable. Keep this window visible for reminders.",
                    );
                    if ui.button("Retry").clicked() {
                        self.desktop.install();
                    }
                });
            }
            if let Some(message) = &self.warning {
                ui.colored_label(t.warning, message);
            }
            if self.page == 0 {
                self.timer(ui);
            } else {
                self.schedule(ui);
            }
        });
        self.shell.finish(ctx);
    }
}
