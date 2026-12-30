use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferences {
    pub work_minutes: u32,
    pub short_seconds: u32,
    pub long_minutes: u32,
    pub long_every: u32,
    pub quiet_seconds: u32,
    pub max_wait_minutes: u32,
    pub snooze_minutes: u32,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            work_minutes: 20,
            short_seconds: 40,
            long_minutes: 5,
            long_every: 4,
            quiet_seconds: 6,
            max_wait_minutes: 3,
            snooze_minutes: 5,
        }
    }
}

impl Preferences {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=120).contains(&self.work_minutes)
            || !(15..=300).contains(&self.short_seconds)
            || !(1..=30).contains(&self.long_minutes)
            || !(2..=12).contains(&self.long_every)
            || !(2..=30).contains(&self.quiet_seconds)
            || self.max_wait_minutes > 30
            || !(1..=60).contains(&self.snooze_minutes)
        {
            return Err("A schedule value is outside its supported range.");
        }
        if self.quiet_seconds >= self.short_seconds {
            return Err("The input gap must be shorter than the short break.");
        }
        if self.long_minutes * 60 <= self.short_seconds {
            return Err("Choose a long break longer than the short break.");
        }
        Ok(())
    }

    fn decode(data: &[u8]) -> Result<Self, String> {
        let prefs: Self = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        prefs.validate()?;
        Ok(prefs)
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read(path) {
            Ok(bytes) => Self::decode(&bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        pulse_ui::save(path, bytes).map_err(|e| e.to_string())
    }

    pub fn work(self) -> u64 {
        u64::from(self.work_minutes) * 60
    }

    pub fn duration(self, kind: Kind) -> u64 {
        match kind {
            Kind::Short => u64::from(self.short_seconds),
            Kind::Long => u64::from(self.long_minutes) * 60,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Short,
    Long,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Short => "Short",
            Self::Long => "Long",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    Clear,
    Fullscreen,
    Presenting,
    Quiet,
    Away,
    Unknown,
}

impl Guard {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clear => "Available",
            Self::Fullscreen => "Full screen",
            Self::Presenting => "Presenting",
            Self::Quiet => "Windows busy or quiet",
            Self::Away => "Session away",
            Self::Unknown => "Detection unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub now: u64,
    pub idle: Option<u64>,
    pub guard: Guard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Work(u64),
    Waiting(u64),
    Reminder,
    Snoozed(u64),
    Break(Kind, u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ToggleHold,
    Snooze,
    Start(Kind),
    Finish,
}

#[derive(Clone, Copy, Debug)]
pub struct Schedule {
    pub prefs: Preferences,
    pub phase: Phase,
    pub held: bool,
    pub sample: Sample,
    pub completed: u32,
    pub last_idle_break: Option<Kind>,
}

impl Schedule {
    pub fn new(prefs: Preferences, sample: Sample) -> Self {
        Self {
            prefs,
            phase: Phase::Work(prefs.work()),
            held: false,
            sample,
            completed: 0,
            last_idle_break: None,
        }
    }

    pub fn next(&self) -> Kind {
        if self.completed + 1 >= self.prefs.long_every {
            Kind::Long
        } else {
            Kind::Short
        }
    }

    pub fn reminder(&self) -> bool {
        self.phase == Phase::Reminder && !self.held
    }

    pub fn can_snooze(&self) -> bool {
        !self.held && matches!(self.phase, Phase::Reminder | Phase::Waiting(_))
    }

    pub fn action(&mut self, action: Action) {
        match action {
            Action::ToggleHold => self.held = !self.held,
            _ if self.held => {}
            Action::Snooze if self.can_snooze() => {
                self.phase = Phase::Snoozed(u64::from(self.prefs.snooze_minutes) * 60);
            }
            Action::Start(kind) if !matches!(self.phase, Phase::Break(..)) => {
                self.phase = Phase::Break(kind, self.prefs.duration(kind));
                self.last_idle_break = None;
            }
            Action::Finish => {
                if let Phase::Break(kind, _) = self.phase {
                    self.complete(kind, false);
                }
            }
            _ => {}
        }
    }

    fn complete(&mut self, kind: Kind, automatic: bool) {
        self.completed = match kind {
            Kind::Short => (self.completed + 1).min(self.prefs.long_every - 1),
            Kind::Long => 0,
        };
        self.phase = Phase::Work(self.prefs.work());
        self.last_idle_break = automatic.then_some(kind);
    }

    /// The only `true` transition is entering Reminder. Rendering a frame,
    /// restoring the icon or remaining idle cannot dispatch another prompt.
    pub fn tick(&mut self, sample: Sample) -> bool {
        let elapsed = sample.now.saturating_sub(self.sample.now);
        self.sample = sample;
        if self.held || elapsed == 0 {
            return false;
        }
        if let Phase::Break(kind, left) = self.phase {
            if elapsed >= left {
                self.complete(kind, false);
            } else {
                self.phase = Phase::Break(kind, left - elapsed);
            }
            return false;
        }

        // GetTickCount64 includes sleep. Treat a missed interval as absence,
        // never as a backlog of work cycles to replay on wake.
        let idle = sample.idle.unwrap_or(0);
        let away = idle.max(elapsed);
        let fresh = self.phase == Phase::Work(self.prefs.work());
        if away >= self.prefs.duration(Kind::Long) {
            if !fresh || self.completed != 0 {
                self.complete(Kind::Long, true);
            }
            return false;
        }
        if away >= self.prefs.duration(self.next()) {
            if !fresh {
                self.complete(self.next(), true);
            }
            return false;
        }
        if sample.idle.is_none() || matches!(sample.guard, Guard::Away | Guard::Unknown) {
            return false;
        }
        let quiet = idle >= u64::from(self.prefs.quiet_seconds);
        let active_time = if elapsed <= 5 { elapsed } else { 0 };
        let waited = match self.phase {
            Phase::Work(left) if !quiet => {
                if left > active_time {
                    self.phase = Phase::Work(left - active_time);
                    return false;
                }
                0
            }
            Phase::Snoozed(left) => {
                if left > elapsed {
                    self.phase = Phase::Snoozed(left - elapsed);
                    return false;
                }
                0
            }
            Phase::Waiting(waited) if sample.guard == Guard::Clear => waited + active_time,
            _ => return false,
        };
        let limit = u64::from(self.prefs.max_wait_minutes) * 60;
        if sample.guard == Guard::Clear
            && idle < u64::from(self.prefs.short_seconds)
            && (quiet || (limit != 0 && waited >= limit))
        {
            self.phase = Phase::Reminder;
            true
        } else {
            self.phase = Phase::Waiting(waited);
            false
        }
    }
}

pub fn time(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(now: u64, idle: u64, guard: Guard) -> Sample {
        Sample {
            now,
            idle: Some(idle),
            guard,
        }
    }

    fn clock() -> Schedule {
        Schedule::new(
            Preferences {
                work_minutes: 1,
                short_seconds: 20,
                long_minutes: 2,
                long_every: 3,
                quiet_seconds: 4,
                max_wait_minutes: 1,
                snooze_minutes: 1,
            },
            sample(0, 0, Guard::Clear),
        )
    }

    fn advance(s: &mut Schedule, seconds: u64, idle: u64, guard: Guard) -> usize {
        (0..seconds)
            .filter(|_| s.tick(sample(s.sample.now + 1, idle, guard)))
            .count()
    }

    #[test]
    fn sustained_input_waits_for_gap_then_notifies_once() {
        let mut s = clock();
        assert_eq!(advance(&mut s, 75, 0, Guard::Clear), 0);
        assert_eq!(s.phase, Phase::Waiting(15));
        assert_eq!(advance(&mut s, 5, 4, Guard::Clear), 1);
        assert_eq!(advance(&mut s, 300, 0, Guard::Clear), 0);
        assert!(s.reminder());
    }

    #[test]
    fn guards_override_grace_deadline_and_input_gap() {
        let mut s = clock();
        assert_eq!(advance(&mut s, 120, 0, Guard::Fullscreen), 0);
        assert_eq!(advance(&mut s, 120, 7, Guard::Presenting), 0);
        assert_eq!(advance(&mut s, 60, 0, Guard::Quiet), 0);
        assert_eq!(advance(&mut s, 59, 0, Guard::Clear), 0);
        assert_eq!(advance(&mut s, 1, 0, Guard::Clear), 1);
    }

    #[test]
    fn snooze_rechecks_activity_and_hold_freezes_the_countdown() {
        let mut s = clock();
        s.prefs.max_wait_minutes = 0;
        advance(&mut s, 60, 0, Guard::Clear);
        advance(&mut s, 1, 4, Guard::Clear);
        s.action(Action::Snooze);
        advance(&mut s, 12, 0, Guard::Clear);
        s.action(Action::ToggleHold);
        advance(&mut s, 900, 600, Guard::Away);
        assert_eq!(s.phase, Phase::Snoozed(48));
        s.action(Action::ToggleHold);
        assert_eq!(advance(&mut s, 48, 0, Guard::Clear), 0);
        assert_eq!(advance(&mut s, 140, 0, Guard::Clear), 0);
        assert_eq!(advance(&mut s, 1, 4, Guard::Clear), 1);
    }

    #[test]
    fn uninterrupted_idle_is_credited_only_once_and_does_not_reprompt_on_return() {
        let mut s = clock();
        advance(&mut s, 60, 0, Guard::Clear);
        let notices = (1..=95)
            .filter(|&idle| s.tick(sample(60 + idle, idle, Guard::Clear)))
            .count();
        assert_eq!(notices, 1);
        assert_eq!(s.completed, 1);
        assert_eq!(s.phase, Phase::Work(60));
        assert_eq!(advance(&mut s, 40, 0, Guard::Clear), 0);
        assert_eq!(s.phase, Phase::Work(20));
    }

    #[test]
    fn long_absence_clears_waiting_without_a_wake_up_prompt() {
        let mut s = clock();
        advance(&mut s, 61, 0, Guard::Fullscreen);
        assert!(!s.tick(sample(18_000, 0, Guard::Clear)));
        assert_eq!(s.phase, Phase::Work(60));
        assert_eq!(s.last_idle_break, Some(Kind::Long));
        assert_eq!(advance(&mut s, 30, 0, Guard::Clear), 0);
    }

    #[test]
    fn long_break_replaces_every_third_short_break() {
        let mut s = clock();
        for _ in 0..2 {
            s.action(Action::Start(s.next()));
            advance(&mut s, 20, 0, Guard::Clear);
        }
        assert_eq!(s.next(), Kind::Long);
        s.action(Action::Start(s.next()));
        advance(&mut s, 40, 35, Guard::Clear);
        assert_eq!(s.phase, Phase::Break(Kind::Long, 80));
        advance(&mut s, 80, 0, Guard::Clear);
        assert_eq!(s.next(), Kind::Short);
        assert_eq!(s.completed, 0);
    }

    #[test]
    fn unavailable_input_does_not_create_activity() {
        let mut s = clock();
        for now in 1..=120 {
            assert!(!s.tick(Sample {
                now,
                idle: None,
                guard: Guard::Clear
            }));
        }
        assert_eq!(s.phase, Phase::Work(60));
    }

    #[test]
    fn round_trip_rejects_conflicting_and_out_of_range_preferences() {
        let mut prefs = clock().prefs;
        let read = |p: Preferences| Preferences::decode(&serde_json::to_vec(&p).unwrap());
        assert_eq!(read(prefs).unwrap(), prefs);
        prefs.quiet_seconds = prefs.short_seconds;
        assert!(read(prefs).is_err());
        prefs.short_seconds = 200;
        assert!(read(prefs).is_err());
        prefs.long_minutes = u32::MAX;
        assert!(read(prefs).is_err());
    }
}
