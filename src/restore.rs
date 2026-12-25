//! Decides how to bring one window to its target. The decision is pure; the
//! Win32 calls that carry it out are in `win32::window`.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::geometry::{FrameInsets, Rect};
use crate::topology::{Monitor, monitor_at};

/// Edges this close to the target count as already in place.
pub const TOLERANCE_PX: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShowState {
    Normal,
    Maximized,
    Minimized,
}

impl ShowState {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Maximized => "maximized",
            Self::Minimized => "minimized",
        }
    }
}

impl FromStr for ShowState {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        [Self::Normal, Self::Maximized, Self::Minimized]
            .into_iter()
            .find(|state| state.label().eq_ignore_ascii_case(s))
            .ok_or(())
    }
}

/// Where a window should be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// The frame the user sees, without invisible borders. For a maximized
    /// window this is the restored size, and its centre picks the monitor.
    pub frame: Rect,
    pub state: ShowState,
}

/// Where a window is now.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub state: ShowState,
    /// `GetWindowRect`, invisible borders included.
    pub window: Rect,
    pub insets: FrameInsets,
    /// The restored window rectangle, in screen coordinates.
    pub normal: Rect,
    /// A minimized window that would come back maximized.
    pub restores_maximized: bool,
}

impl Placement {
    /// The frame the user sees, or for a minimized window the one it reopens at.
    pub const fn frame(&self) -> Rect {
        match self.state {
            ShowState::Minimized => self.insets.shrink(&self.normal),
            ShowState::Normal | ShowState::Maximized => self.insets.shrink(&self.window),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    AlreadyThere,
    /// The target is not on any connected monitor, so leave the window alone.
    OffScreen,
    Move {
        /// Leave the maximized state first, or the window cannot change monitor.
        unmaximize: bool,
        window: Rect,
        maximize: bool,
    },
    /// The window is maximized where it should be. Only the size it returns to
    /// is wrong, which nobody sees yet. Windows changes that size when a window
    /// moves to a monitor with another scale.
    SetNormal {
        window: Rect,
        workspace_origin: (i32, i32),
    },
    /// Keep the window minimized, or minimize it, and set where it reopens.
    Minimize {
        window: Rect,
        restores_maximized: bool,
        workspace_origin: (i32, i32),
    },
}

pub fn plan(current: &Placement, target: &Target, monitors: &[Monitor]) -> Plan {
    let Some(target_monitor) = monitor_at(monitors, target.frame.center()) else {
        return Plan::OffScreen;
    };
    let window = current.insets.expand(&target.frame);
    let maximize = target.state == ShowState::Maximized;

    match (current.state, target.state) {
        // A window the user minimized is never popped open, it only gets the
        // right place to reopen at.
        (ShowState::Minimized, _) | (_, ShowState::Minimized) => {
            if current.state == ShowState::Minimized
                && current.normal.close_to(&window, TOLERANCE_PX)
                && current.restores_maximized == maximize
            {
                return Plan::AlreadyThere;
            }
            Plan::Minimize {
                window,
                restores_maximized: maximize,
                workspace_origin: monitors[target_monitor].workspace_origin(),
            }
        }
        (ShowState::Maximized, ShowState::Maximized)
            if monitor_at(monitors, current.window.center()) == Some(target_monitor) =>
        {
            if current.normal.close_to(&window, TOLERANCE_PX) {
                return Plan::AlreadyThere;
            }
            Plan::SetNormal {
                window,
                workspace_origin: monitors[target_monitor].workspace_origin(),
            }
        }
        (ShowState::Normal, ShowState::Normal)
            if current.frame().close_to(&target.frame, TOLERANCE_PX) =>
        {
            Plan::AlreadyThere
        }
        (state, _) => Plan::Move {
            unmaximize: state == ShowState::Maximized,
            window,
            maximize,
        },
    }
}

/// A window that covers its whole monitor without being maximized: a game or a
/// video in fullscreen.
pub fn is_fullscreen(current: &Placement, monitors: &[Monitor]) -> bool {
    current.state == ShowState::Normal && monitors.iter().any(|m| m.bounds == current.frame())
}

/// The target that describes where a window is now, for pinning it. `None` when
/// it is on no monitor.
pub fn capture(current: &Placement, monitors: &[Monitor]) -> Option<Target> {
    let state = current.state;
    let mut frame = current.frame();
    if state == ShowState::Maximized {
        // Save the restored size. Windows may still have it on the monitor the
        // window came from, so centre it on the one it is maximized on.
        let monitor = monitor_at(monitors, current.window.center())?;
        frame = current.insets.shrink(&current.normal);
        if monitor_at(monitors, frame.center()) != Some(monitor) {
            frame = frame.centered_in(&monitors[monitor].work);
        }
    }
    monitor_at(monitors, frame.center()).map(|_| Target { frame, state })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::tests::three_monitors;

    const INSETS: FrameInsets = FrameInsets {
        left: 7,
        top: 0,
        right: 7,
        bottom: 7,
    };
    const ON_PORTRAIT: Rect = Rect::from_xywh(2560, 289, 1080, 1200);

    fn at(frame: Rect, state: ShowState) -> Placement {
        let window = INSETS.expand(&frame);
        Placement {
            state,
            window,
            insets: INSETS,
            normal: window,
            restores_maximized: false,
        }
    }

    fn target(state: ShowState) -> Target {
        Target {
            frame: ON_PORTRAIT,
            state,
        }
    }

    #[test]
    fn leaves_a_window_that_is_in_place() {
        let mut frame = ON_PORTRAIT;
        frame.left += 2;
        let current = at(frame, ShowState::Normal);
        let plan = plan(&current, &target(ShowState::Normal), &three_monitors());
        assert_eq!(plan, Plan::AlreadyThere);
    }

    #[test]
    fn moves_with_borders_added() {
        let current = at(Rect::from_xywh(0, 0, 500, 500), ShowState::Normal);
        assert_eq!(
            plan(&current, &target(ShowState::Normal), &three_monitors()),
            Plan::Move {
                unmaximize: false,
                window: Rect::from_xywh(2553, 289, 1094, 1207),
                maximize: false,
            }
        );
    }

    #[test]
    fn maximized_on_the_wrong_monitor_is_restored_first() {
        let current = at(Rect::from_xywh(0, 0, 2560, 1380), ShowState::Maximized);
        assert_eq!(
            plan(&current, &target(ShowState::Maximized), &three_monitors()),
            Plan::Move {
                unmaximize: true,
                window: INSETS.expand(&ON_PORTRAIT),
                maximize: true,
            }
        );
    }

    #[test]
    fn maximized_on_the_right_monitor_is_left_alone() {
        let mut current = at(Rect::from_xywh(2560, 289, 1080, 1920), ShowState::Maximized);
        current.normal = INSETS.expand(&ON_PORTRAIT);
        assert_eq!(
            plan(&current, &target(ShowState::Maximized), &three_monitors()),
            Plan::AlreadyThere
        );
    }

    #[test]
    fn corrects_the_size_under_a_maximized_window() {
        let mut current = at(Rect::from_xywh(2560, 289, 1080, 1920), ShowState::Maximized);
        // What a move from 125% to 100% leaves behind.
        current.normal = Rect::from_xywh(2553, 289, 875, 966);
        assert_eq!(
            plan(&current, &target(ShowState::Maximized), &three_monitors()),
            Plan::SetNormal {
                window: INSETS.expand(&ON_PORTRAIT),
                workspace_origin: (0, 0),
            }
        );
    }

    #[test]
    fn minimized_window_stays_minimized() {
        let current = at(Rect::from_xywh(0, 0, 500, 500), ShowState::Minimized);
        assert_eq!(
            plan(&current, &target(ShowState::Maximized), &three_monitors()),
            Plan::Minimize {
                window: INSETS.expand(&ON_PORTRAIT),
                restores_maximized: true,
                workspace_origin: (0, 0),
            }
        );
        let settled = at(ON_PORTRAIT, ShowState::Minimized);
        assert_eq!(
            plan(&settled, &target(ShowState::Normal), &three_monitors()),
            Plan::AlreadyThere
        );
    }

    #[test]
    fn never_moves_to_a_missing_monitor() {
        let only_primary = &three_monitors()[..1];
        let current = at(Rect::from_xywh(0, 0, 500, 500), ShowState::Normal);
        assert_eq!(
            plan(&current, &target(ShowState::Normal), only_primary),
            Plan::OffScreen
        );
    }

    #[test]
    fn captures_what_plan_calls_in_place() {
        let monitors = three_monitors();
        for state in [
            ShowState::Normal,
            ShowState::Maximized,
            ShowState::Minimized,
        ] {
            let current = at(ON_PORTRAIT, state);
            let target = capture(&current, &monitors).unwrap();
            assert_eq!(
                target,
                Target {
                    frame: ON_PORTRAIT,
                    state
                }
            );
            assert_eq!(plan(&current, &target, &monitors), Plan::AlreadyThere);
        }
    }

    #[test]
    fn captures_the_monitor_a_window_is_maximized_on() {
        let monitors = three_monitors();
        let mut current = at(
            Rect::from_xywh(-1920, 361, 1920, 1080),
            ShowState::Maximized,
        );
        current.normal = INSETS.expand(&Rect::from_xywh(100, 100, 2200, 800));
        let target = capture(&current, &monitors).unwrap();
        assert_eq!(target.frame, Rect::from_xywh(-1920, 501, 1920, 800));
        // Nothing the user can see has to change.
        let plan = plan(&current, &target, &monitors);
        assert!(matches!(plan, Plan::SetNormal { .. }), "{plan:?}");
    }

    #[test]
    fn does_not_capture_an_off_screen_window() {
        let current = at(Rect::from_xywh(9000, 0, 500, 500), ShowState::Normal);
        assert_eq!(capture(&current, &three_monitors()), None);
    }

    #[test]
    fn detects_fullscreen() {
        let monitors = three_monitors();
        let whole = monitors[0].bounds;
        assert!(is_fullscreen(&at(whole, ShowState::Normal), &monitors));
        assert!(!is_fullscreen(&at(whole, ShowState::Maximized), &monitors));
        let work = monitors[0].work;
        assert!(!is_fullscreen(&at(work, ShowState::Normal), &monitors));
    }
}
