//! When to restore: debounce, repeat passes and cooldown. Pure state, the
//! timers themselves are in `app`.

use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Startup,
    DisplayChanged,
    DisplayOn,
    DisplayOff,
    Locked,
    Unlocked,
    Resumed,
}

/// A restore runs in passes. The first moves windows, the second corrects those
/// that moved again or changed size, and the last only reports what is left.
pub const LAST_PASS: u8 = 3;

#[derive(Debug, Default)]
pub struct Scheduler {
    locked: bool,
    display_off: bool,
    /// The pass that runs when the timer fires, 0 when none is planned.
    pass: u8,
}

impl Scheduler {
    /// Returns true when the restore timer has to start over.
    pub fn trigger(&mut self, trigger: Trigger) -> bool {
        let restart = match trigger {
            Trigger::Startup | Trigger::DisplayChanged | Trigger::Resumed => true,
            // Also sent when dimming ends, and once at startup.
            Trigger::DisplayOn if !self.display_off => return false,
            Trigger::DisplayOn => {
                self.display_off = false;
                true
            }
            Trigger::Unlocked => {
                self.locked = false;
                true
            }
            Trigger::Locked => {
                self.locked = true;
                false
            }
            Trigger::DisplayOff => {
                self.display_off = true;
                false
            }
        };
        self.pass = u8::from(restart && self.ready());
        self.pass != 0
    }

    /// While locked or with the monitors off, Windows may still be rearranging
    /// things. The unlock or display-on event starts the restore instead.
    pub const fn ready(&self) -> bool {
        !self.locked && !self.display_off
    }

    /// The pass to run now, if any.
    pub fn due(&self) -> Option<u8> {
        (self.pass != 0 && self.ready()).then_some(self.pass)
    }

    /// Ends the current pass. Returns true when another one has to follow.
    pub fn finish(&mut self, all_in_place: bool) -> bool {
        // The second pass always runs: a late monitor can still move a window
        // that was in place during the first.
        let again = self.pass == 1 || (self.pass < LAST_PASS && !all_in_place);
        self.pass = if again { self.pass + 1 } else { 0 };
        again
    }
}

/// Remembers which windows tackback just moved, so the events that causes do
/// not start another move.
#[derive(Debug, Default)]
pub struct Cooldown(HashMap<isize, Instant>);

impl Cooldown {
    const LENGTH: Duration = Duration::from_millis(1500);

    pub fn start(&mut self, window: isize, now: Instant) {
        self.0.retain(|_, since| now - *since < Self::LENGTH);
        self.0.insert(window, now);
    }

    pub fn active(&self, window: isize, now: Instant) -> bool {
        self.0
            .get(&window)
            .is_some_and(|since| now - *since < Self::LENGTH)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlock_starts_a_restore() {
        let mut s = Scheduler::default();
        assert!(!s.trigger(Trigger::Locked));
        assert!(!s.trigger(Trigger::DisplayOff));
        // Monitors come back one by one while the PC is still locked.
        assert!(!s.trigger(Trigger::DisplayChanged));
        assert!(!s.trigger(Trigger::DisplayOn));
        assert!(!s.trigger(Trigger::DisplayChanged));
        assert_eq!(s.due(), None);
        assert!(s.trigger(Trigger::Unlocked));
        assert_eq!(s.due(), Some(1));
    }

    #[test]
    fn unlocking_before_the_monitors_are_on_waits_for_them() {
        let mut s = Scheduler::default();
        s.trigger(Trigger::Locked);
        s.trigger(Trigger::DisplayOff);
        assert!(!s.trigger(Trigger::Unlocked));
        assert!(s.trigger(Trigger::DisplayOn));
    }

    #[test]
    fn repeated_display_on_is_ignored() {
        let mut s = Scheduler::default();
        assert!(!s.trigger(Trigger::DisplayOn));
        assert_eq!(s.due(), None);
        // It must not cancel a restore that is already planned either.
        s.trigger(Trigger::Startup);
        assert!(!s.trigger(Trigger::DisplayOn));
        assert_eq!(s.due(), Some(1));
    }

    #[test]
    fn locking_cancels_a_planned_restore() {
        let mut s = Scheduler::default();
        assert!(s.trigger(Trigger::DisplayChanged));
        s.trigger(Trigger::Locked);
        assert_eq!(s.due(), None);
    }

    #[test]
    fn passes_stop_when_everything_is_in_place() {
        let mut s = Scheduler::default();
        s.trigger(Trigger::Startup);
        assert!(s.finish(true));
        assert_eq!(s.due(), Some(2));
        assert!(!s.finish(true));
        assert_eq!(s.due(), None);
    }

    #[test]
    fn passes_never_go_on_forever() {
        let mut s = Scheduler::default();
        s.trigger(Trigger::Startup);
        assert!(s.finish(false));
        assert!(s.finish(false));
        assert_eq!(s.due(), Some(LAST_PASS));
        assert!(!s.finish(false));
    }

    #[test]
    fn a_new_event_starts_over() {
        let mut s = Scheduler::default();
        s.trigger(Trigger::Startup);
        s.finish(false);
        assert!(s.trigger(Trigger::DisplayChanged));
        assert_eq!(s.due(), Some(1));
    }

    #[test]
    fn cooldown_ends() {
        let mut cooldown = Cooldown::default();
        let start = Instant::now();
        cooldown.start(7, start);
        assert!(cooldown.active(7, start + Duration::from_millis(1000)));
        assert!(!cooldown.active(7, start + Duration::from_millis(1500)));
        assert!(!cooldown.active(8, start));
    }
}
