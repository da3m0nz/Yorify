//! Wakes a sleeping computer for alarms (scheduler "play" tasks with `wake`).
//!
//! * Windows: a waitable timer that may resume the system (no rights needed;
//!   "Allow wake timers" must be on in the power plan, which it is by default
//!   on mains power).
//! * macOS: `pmset`, which needs an administrator, so you're asked for your
//!   password when you save an alarm; a repeating alarm is saved once.
//! * Linux: not possible without root, so not offered.

use crate::scheduler::Task;
use chrono::{DateTime, Datelike, Duration, Local, NaiveTime, TimeZone};

/// Wake a minute early, so the computer is ready when the alarm plays.
const EARLY_SECS: i64 = 60;


/// The next time an alarm needs the computer awake, after `now`.
pub fn next_wake(tasks: &[Task], now: DateTime<Local>) -> Option<DateTime<Local>> {
    tasks
        .iter()
        .filter(|t| t.enabled && t.wake && t.action == "play" && t.trigger == "time")
        .filter_map(|t| next_time(t, now))
        .map(|at| at - Duration::seconds(EARLY_SECS))
        .filter(|at| *at > now)
        .min()
}

/// When a time task runs next (today or on one of its days).
fn next_time(t: &Task, now: DateTime<Local>) -> Option<DateTime<Local>> {
    let time = NaiveTime::parse_from_str(&t.time, "%H:%M").ok()?;
    (0..8).find_map(|d| {
        let day = now.date_naive() + Duration::days(d);
        let at = Local.from_local_datetime(&day.and_time(time)).earliest()?;
        let weekday = day.weekday().num_days_from_sunday() as u8;
        (at - Duration::seconds(EARLY_SECS) > now && (t.days.is_empty() || t.days.contains(&weekday))).then_some(at)
    })
}

/// Sets the wake-up for the current tasks. `asked` is true when the user just
/// saved the schedule (macOS may then ask for the password).
pub fn update(tasks: &[Task], asked: bool) {
    let next = next_wake(tasks, Local::now());
    #[cfg(windows)]
    {
        let _ = asked;
        win::arm(next);
    }
    #[cfg(target_os = "macos")]
    if asked {
        mac::arm(tasks, next);
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = (next, asked);
}

#[cfg(windows)]
mod win {
    use chrono::{DateTime, Local};
    use std::sync::Mutex;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Threading::{CancelWaitableTimer, CreateWaitableTimerW, SetWaitableTimer};

    struct Timer(HANDLE);
    unsafe impl Send for Timer {}
    static TIMER: Mutex<Option<Timer>> = Mutex::new(None);

    pub fn arm(at: Option<DateTime<Local>>) {
        let mut t = TIMER.lock().unwrap();
        if t.is_none() {
            match unsafe { CreateWaitableTimerW(None, true, windows::core::PCWSTR::null()) } {
                Ok(h) => *t = Some(Timer(h)),
                Err(e) => {
                    log::warn!("wake timer: {e}");
                    return;
                }
            }
        }
        let h = t.as_ref().unwrap().0;
        match at {
            Some(at) => {
                // Absolute time: 100 ns steps since 1601 (UTC).
                let due: i64 = (at.timestamp() + 11_644_473_600) * 10_000_000;
                if let Err(e) = unsafe { SetWaitableTimer(h, &due, 0, None, None, true) } {
                    log::warn!("wake timer: {e}");
                } else {
                    log::info!("the computer will wake at {at}");
                }
            }
            None => unsafe {
                let _ = CancelWaitableTimer(h);
            },
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::process::Command;

    /// One password prompt: cancels Yorify's earlier wake-ups and sets the new ones.
    pub fn arm(tasks: &[Task], next: Option<DateTime<Local>>) {
        let mut script = vec!["pmset repeat cancel".to_string()];
        // A repeating alarm: one repeating wake-up (pmset keeps only one).
        let repeating = tasks
            .iter()
            .find(|t| t.enabled && t.wake && t.action == "play" && t.trigger == "time" && !t.days.is_empty());
        if let Some(t) = repeating {
            if let Ok(time) = NaiveTime::parse_from_str(&t.time, "%H:%M") {
                let early = time - Duration::seconds(EARLY_SECS);
                let days: String = [(1, 'M'), (2, 'T'), (3, 'W'), (4, 'R'), (5, 'F'), (6, 'S'), (0, 'U')]
                    .iter()
                    .filter(|(d, _)| t.days.contains(d))
                    .map(|(_, c)| *c)
                    .collect();
                script.push(format!("pmset repeat wakeorpoweron {days} {}", early.format("%H:%M:%S")));
            }
        }
        if let Some(at) = next {
            script.push(format!("pmset schedule wake '{}'", at.format("%m/%d/%y %H:%M:%S")));
        }
        if repeating.is_none() && next.is_none() {
            return;
        }
        let shell = script.join("; ");
        let apple = format!("do shell script \"{shell}\" with administrator privileges with prompt \"Yorify wants to wake your Mac for your alarm.\"");
        if let Err(e) = Command::new("osascript").args(["-e", &apple]).spawn() {
            log::warn!("pmset: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_wake_time() {
        let now = Local.with_ymd_and_hms(2026, 12, 18, 22, 0, 0).unwrap(); // a Friday
        let alarm = |time: &str, days: Vec<u8>| Task {
            enabled: true,
            wake: true,
            action: "play".into(),
            trigger: "time".into(),
            time: time.into(),
            days,
            ..Default::default()
        };
        // Tonight's time has passed: tomorrow, a minute early.
        let w = next_wake(&[alarm("07:00", vec![])], now).unwrap();
        assert_eq!(w, Local.with_ymd_and_hms(2026, 12, 19, 6, 59, 0).unwrap());
        // Weekdays only: Monday.
        let w = next_wake(&[alarm("07:00", vec![1, 2, 3, 4, 5])], now).unwrap();
        assert_eq!(w, Local.with_ymd_and_hms(2026, 12, 21, 6, 59, 0).unwrap());
        // Later tonight; the earliest of several wins; tasks without wake don't count.
        let mut off = alarm("22:30", vec![]);
        off.wake = false;
        let w = next_wake(&[alarm("23:00", vec![]), off], now).unwrap();
        assert_eq!(w, Local.with_ymd_and_hms(2026, 12, 18, 22, 59, 0).unwrap());
        assert_eq!(next_wake(&[], now), None);
    }
}
