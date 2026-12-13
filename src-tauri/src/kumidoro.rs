use serde::Serialize;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    Focus,
    Break,
}

pub enum Transition {
    BreakStarted,
    BreakOver,
}

struct Timer {
    phase: Phase,
    label: Option<String>,
    ends: Option<Instant>,
    paused_left: Option<Duration>,
    focus: Duration,
    rest: Duration,
}

/// What the outside world gets to see. Deliberately no time left.
#[derive(Serialize, Clone, PartialEq)]
pub struct Status {
    phase: &'static str,
    label: Option<String>,
    paused: bool,
}

static TIMER: Mutex<Timer> = Mutex::new(Timer {
    phase: Phase::Idle,
    label: None,
    ends: None,
    paused_left: None,
    focus: Duration::from_secs(60 * 60),
    rest: Duration::from_secs(15 * 60),
});

impl Timer {
    fn status(&self) -> Status {
        Status {
            phase: match self.phase {
                Phase::Idle => "idle",
                Phase::Focus => "focus",
                Phase::Break => "break",
            },
            label: self.label.clone(),
            paused: self.paused_left.is_some(),
        }
    }

    fn start(&mut self, label: Option<String>, minutes: Option<u64>, now: Instant) {
        let length = minutes
            .map(|m| Duration::from_secs(m * 60))
            .unwrap_or(self.focus);
        self.phase = Phase::Focus;
        self.label = label;
        self.paused_left = None;
        self.ends = Some(now + length);
    }

    fn pause(&mut self, now: Instant) {
        if let Some(end) = self.ends.take() {
            self.paused_left = Some(end.saturating_duration_since(now));
        }
    }

    fn resume(&mut self, now: Instant) {
        if let Some(left) = self.paused_left.take() {
            self.ends = Some(now + left);
        }
    }

    fn stop(&mut self) {
        self.phase = Phase::Idle;
        self.label = None;
        self.ends = None;
        self.paused_left = None;
    }

    fn tick(&mut self, now: Instant) -> Option<Transition> {
        let end = self.ends?;
        if now < end {
            return None;
        }
        match self.phase {
            Phase::Focus => {
                self.phase = Phase::Break;
                self.ends = Some(now + self.rest);
                Some(Transition::BreakStarted)
            }
            Phase::Break => {
                self.stop();
                Some(Transition::BreakOver)
            }
            Phase::Idle => None,
        }
    }
}

fn with<T>(f: impl FnOnce(&mut Timer) -> T) -> T {
    f(&mut TIMER.lock().unwrap())
}

pub fn emit(app: &AppHandle) {
    let _ = app.emit("kumidoro", with(|t| t.status()));
}

pub fn is_idle() -> bool {
    with(|t| t.phase == Phase::Idle)
}

pub fn apply_durations(focus_minutes: u64, break_minutes: u64) {
    with(|t| {
        t.focus = Duration::from_secs(focus_minutes.max(1) * 60);
        t.rest = Duration::from_secs(break_minutes.max(1) * 60);
    });
}

/// Returns the durations now in effect, in minutes.
pub fn set_durations(focus_minutes: Option<u64>, break_minutes: Option<u64>) -> (u64, u64) {
    let s = crate::settings::update(|s| {
        if let Some(f) = focus_minutes {
            s.focus_minutes = f.max(1);
        }
        if let Some(b) = break_minutes {
            s.break_minutes = b.max(1);
        }
    });
    apply_durations(s.focus_minutes, s.break_minutes);
    (s.focus_minutes, s.break_minutes)
}

fn notify(app: &AppHandle, transition: Transition, label: Option<String>) {
    let (title, body) = match transition {
        Transition::BreakStarted => (
            "Tauon paikka",
            match label {
                Some(l) => format!("{l} saa odottaa. Nouse hetkeksi koneelta."),
                None => "Nouse hetkeksi koneelta.".to_string(),
            },
        ),
        Transition::BreakOver => (
            "Tauko ohi",
            "Aloita uusi sessio, kun oot valmis.".to_string(),
        ),
    };
    let _ = app.notification().builder().title(title).body(body).show();
}

// Plain functions so the MCP server and mode switcher can use the same logic later.
pub fn start(label: Option<String>, minutes: Option<u64>) {
    with(|t| t.start(label, minutes, Instant::now()));
}
pub fn pause() {
    with(|t| t.pause(Instant::now()));
}
pub fn resume() {
    with(|t| t.resume(Instant::now()));
}
pub fn stop() {
    with(|t| t.stop());
}
pub fn status() -> Status {
    with(|t| t.status())
}

pub fn start_loop(app: AppHandle) {
    let s = crate::settings::get();
    apply_durations(s.focus_minutes, s.break_minutes);
    with(|t| {
        t.focus = Duration::from_secs(s.focus_minutes.max(1) * 60);
        t.rest = Duration::from_secs(s.break_minutes.max(1) * 60);
    });

    thread::spawn(move || {
        let mut last: Option<Status> = None;
        loop {
            thread::sleep(Duration::from_secs(1));
            let (transition, now) = with(|t| {
                let label = t.label.clone();
                (t.tick(Instant::now()).map(|tr| (tr, label)), t.status())
            });
            if let Some((tr, label)) = transition {
                notify(&app, tr, label);
            }
            if last.as_ref() != Some(&now) {
                let _ = app.emit("kumidoro", &now);
                last = Some(now);
            }
        }
    });
}

#[tauri::command]
pub fn kumidoro_start(app: AppHandle, label: Option<String>, minutes: Option<u64>) {
    start(label, minutes);
    emit(&app);
}

#[tauri::command]
pub fn kumidoro_pause(app: AppHandle) {
    pause();
    emit(&app);
}

#[tauri::command]
pub fn kumidoro_resume(app: AppHandle) {
    resume();
    emit(&app);
}

#[tauri::command]
pub fn kumidoro_stop(app: AppHandle) {
    stop();
    emit(&app);
}

#[tauri::command]
pub fn kumidoro_status() -> Status {
    status()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: Duration = Duration::from_secs(60);

    fn timer() -> Timer {
        Timer {
            phase: Phase::Idle,
            label: None,
            ends: None,
            paused_left: None,
            focus: MIN * 60,
            rest: MIN * 15,
        }
    }

    #[test]
    fn focus_turns_into_break() {
        let (mut t, t0) = (timer(), Instant::now());
        t.start(Some("kuiske".into()), None, t0);
        assert!(t.tick(t0 + MIN * 59).is_none());
        assert!(matches!(
            t.tick(t0 + MIN * 60),
            Some(Transition::BreakStarted)
        ));
        assert_eq!(t.status().phase, "break");
        assert_eq!(t.status().label.as_deref(), Some("kuiske"));
    }

    #[test]
    fn break_over_waits_idle() {
        let (mut t, t0) = (timer(), Instant::now());
        t.start(None, None, t0);
        t.tick(t0 + MIN * 60);
        assert!(t.tick(t0 + MIN * 74).is_none());
        assert!(matches!(t.tick(t0 + MIN * 75), Some(Transition::BreakOver)));
        assert_eq!(t.status().phase, "idle");
        assert!(
            t.tick(t0 + MIN * 500).is_none(),
            "should not start a new session by itself"
        );
    }

    #[test]
    fn custom_length_overrides_default() {
        let (mut t, t0) = (timer(), Instant::now());
        t.start(None, Some(1), t0);
        assert!(matches!(t.tick(t0 + MIN), Some(Transition::BreakStarted)));
    }

    #[test]
    fn pause_freezes_time() {
        let (mut t, t0) = (timer(), Instant::now());
        t.start(None, None, t0);
        t.pause(t0 + MIN * 10);
        assert!(t.status().paused);
        assert!(t.tick(t0 + MIN * 120).is_none());
        t.resume(t0 + MIN * 120);
        assert!(t.tick(t0 + MIN * 169).is_none());
        assert!(matches!(
            t.tick(t0 + MIN * 170),
            Some(Transition::BreakStarted)
        ));
    }

    #[test]
    fn stop_clears_everything() {
        let (mut t, t0) = (timer(), Instant::now());
        t.start(Some("x".into()), None, t0);
        t.stop();
        let s = t.status();
        assert_eq!((s.phase, s.label, s.paused), ("idle", None, false));
    }

    #[test]
    fn status_never_exposes_time() {
        let (mut t, t0) = (timer(), Instant::now());
        t.start(Some("x".into()), None, t0);
        let json = serde_json::to_value(t.status()).unwrap();
        let mut keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["label", "paused", "phase"]);
    }
}
