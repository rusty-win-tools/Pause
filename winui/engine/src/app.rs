use anyhow::{Context, Result, anyhow, bail, ensure};
use rusty_pause_engine::{
    schedule::{Action, Guard, Kind, Phase, Preferences, Sample, Schedule, time},
    signals,
};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    os::windows::fs::OpenOptionsExt,
    path::PathBuf,
};

#[derive(Default)]
pub struct Engine {
    timer: Option<Timer>,
}

struct Timer {
    _lock: File,
    path: PathBuf,
    warning: Option<String>,
    schedule: Schedule,
}

fn describe(s: Schedule) -> Value {
    let next = s.next();
    let duration = s.prefs.duration(next);
    let (phase, caption, left, total) = match s.phase {
        Phase::Work(left) => ("work", "Active time remaining", left, s.prefs.work()),
        Phase::Waiting(_) => ("waiting", "Waiting for a gap · planned break", duration, 0),
        Phase::Reminder => ("due", "Break ready", duration, 0),
        Phase::Snoozed(left) => (
            "snooze",
            "Snoozed · next check in",
            left,
            u64::from(s.prefs.snooze_minutes) * 60,
        ),
        Phase::Break(kind, left) => ("rest", "Break time left", left, s.prefs.duration(kind)),
    };
    let progress = if total == 0 {
        100.0
    } else {
        100.0 * (1.0 - left as f64 / total as f64)
    };
    let current = match s.phase {
        Phase::Break(kind, _) => kind,
        _ => next,
    };
    let guidance = if s.held {
        "On hold. The countdown is frozen and reminders are silent until you resume.".into()
    } else if phase == "rest" {
        "Step away for a moment. A fresh work interval starts automatically.".into()
    } else if s.reminder() {
        "Start a break or snooze. A full break away from input also counts.".into()
    } else if s.sample.guard != Guard::Clear {
        format!(
            "{} · reminders wait until Windows is available.",
            s.sample.guard.label()
        )
    } else {
        match s.phase {
            Phase::Waiting(waited) => {
                let limit = u64::from(s.prefs.max_wait_minutes) * 60;
                let fallback = if limit == 0 {
                    "No fallback deadline.".into()
                } else {
                    format!(
                        "Fallback in {} of available time.",
                        time(limit.saturating_sub(waited))
                    )
                };
                format!(
                    "Looking for {} seconds without input. {fallback}",
                    s.prefs.quiet_seconds
                )
            }
            Phase::Snoozed(_) => "After snoozing, reminders still wait for a suitable gap.".into(),
            _ if s
                .sample
                .idle
                .is_some_and(|v| v >= s.prefs.quiet_seconds.into()) =>
            {
                "Work time paused. Staying away for a full break counts automatically.".into()
            }
            _ => format!(
                "After this interval, Pause waits for a {}-second input gap.",
                s.prefs.quiet_seconds
            ),
        }
    };
    let tip = if s.held {
        "Pause · On hold".into()
    } else {
        match s.phase {
            Phase::Work(left) => format!(
                "Pause · {} break in {} min of activity",
                next.label(),
                left.div_ceil(60)
            ),
            Phase::Waiting(_) => "Pause · Waiting for a gap".into(),
            Phase::Reminder => format!("Pause · {} break ready", next.label()),
            Phase::Snoozed(left) => format!("Pause · Snoozed for {} min", left.div_ceil(60)),
            Phase::Break(kind, left) => {
                format!("Pause · {} break · {} left", kind.label(), time(left))
            }
        }
    };
    json!({
        "phase": phase, "caption": caption, "time": time(left), "progress": progress,
        "current": current.label(), "next": next.label(), "duration": time(duration),
        "held": s.held, "can_snooze": s.can_snooze(), "due": s.reminder(), "guidance": guidance,
        "completed": s.completed, "away": s.last_idle_break.map(Kind::label), "guard": s.sample.guard.label(),
        "idle": s.sample.idle.map(time), "prefs": s.prefs, "tip": tip
    })
}

fn advance(
    timer: &mut Schedule,
    sample: Sample,
    op: &str,
    saved: Option<Preferences>,
) -> Result<Value> {
    let was_due = timer.reminder();
    let alert = timer.tick(sample);
    match op {
        "load" | "tick" => {}
        "hold" => timer.action(Action::ToggleHold),
        "snooze" => timer.action(Action::Snooze),
        "start" => timer.action(Action::Start(timer.next())),
        "long" => timer.action(Action::Start(Kind::Long)),
        "finish" => timer.action(Action::Finish),
        "save" => {
            let held = timer.held;
            *timer = Schedule::new(saved.context("Provide the new schedule.")?, sample);
            timer.held = held;
        }
        _ => bail!("Unknown break timer command."),
    }
    let mut state = describe(*timer);
    state["notify"] = json!(alert && timer.reminder());
    state["withdraw"] = json!(was_due && !timer.reminder());
    Ok(state)
}

impl Engine {
    pub fn handle(&mut self, request: &Value) -> Result<Value> {
        let op = request["op"].as_str().context("Choose a timer action.")?;
        if op == "validate" {
            let prefs: Preferences = serde_json::from_value(request["prefs"].clone())?;
            prefs.validate().map_err(|message| anyhow!(message))?;
            let short = prefs.long_every - 1;
            let rest = prefs.short_seconds * short + prefs.long_minutes * 60;
            return Ok(
                json!({"summary": format!("{short} short, then 1 long · {} min activity and {} of breaks per cycle. Time away can satisfy a break.",
                prefs.work_minutes * prefs.long_every, time(rest.into()))}),
            );
        }
        let hwnd = request["window"].as_u64().context("No timer window.")?;
        ensure!(hwnd != 0, "No timer window.");
        let sample = signals::sample(hwnd as _);
        if self.timer.is_none() {
            let folder = crate::data_dir()?;
            let lock = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(folder.join("timer.lock"))
                .context("Close any other Pause preview first")?;
            let path = folder.join("schedule.json");
            let loaded = Preferences::load(&path);
            let warning = loaded
                .as_ref()
                .err()
                .map(|e| format!("Using defaults. Could not read schedule.json: {e}"));
            self.timer = Some(Timer {
                _lock: lock,
                path,
                warning,
                schedule: Schedule::new(loaded.unwrap_or_default(), sample),
            });
        }
        let timer = self.timer.as_mut().context("Timer not initialized.")?;
        let prefs = if op == "save" {
            ensure!(
                timer.warning.is_none() || request["replace"] == true,
                "Confirm replacing the unreadable schedule."
            );
            let prefs: Preferences = serde_json::from_value(request["prefs"].clone())?;
            prefs
                .save(&timer.path)
                .map_err(|message| anyhow!(message))?;
            timer.warning = None;
            Some(prefs)
        } else {
            None
        };
        let mut result = advance(&mut timer.schedule, sample, op, prefs)?;
        result["warning"] = json!(timer.warning);
        if op == "load" {
            result["defaults"] = json!(Preferences::default());
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(now: u64) -> Sample {
        Sample {
            now,
            idle: Some(6),
            guard: Guard::Clear,
        }
    }

    #[test]
    fn draft_validation_never_starts_or_resets_a_timer() {
        let mut engine = Engine::default();
        let mut draft = json!({"op":"validate", "prefs":Preferences::default()});
        let check = engine.handle(&draft).unwrap();
        assert!(check["summary"].as_str().unwrap().contains("07:00"));
        draft["prefs"]["short_seconds"] = json!(20);
        draft["prefs"]["quiet_seconds"] = json!(20);
        assert!(engine.handle(&draft).is_err());
        assert!(engine.timer.is_none());
    }

    #[test]
    fn alert_fires_once_then_withdraws_and_does_not_realert_after_hold() {
        let mut clock = Schedule::new(Preferences::default(), sample(0));
        clock.phase = Phase::Waiting(0);
        assert_eq!(
            advance(&mut clock, sample(1), "tick", None).unwrap()["notify"],
            true
        );
        assert_eq!(
            advance(&mut clock, sample(2), "tick", None).unwrap()["notify"],
            false
        );
        assert_eq!(
            advance(&mut clock, sample(3), "hold", None).unwrap()["withdraw"],
            true
        );
        let resumed = advance(&mut clock, sample(4), "hold", None).unwrap();
        assert_eq!(resumed["notify"], false);
        assert_eq!(resumed["due"], true);
    }

    #[test]
    fn saved_schedule_resets_cycle_but_preserves_manual_hold() {
        let mut clock = Schedule::new(Preferences::default(), sample(0));
        clock.completed = 2;
        clock.held = true;
        let prefs = Preferences {
            work_minutes: 45,
            ..Preferences::default()
        };
        let result = advance(&mut clock, sample(1), "save", Some(prefs)).unwrap();
        assert_eq!(result["completed"], 0);
        assert_eq!(result["held"], true);
        assert_eq!(result["time"], "45:00");
    }
}
