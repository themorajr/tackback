//! What tackback knows about the connected monitors.

use crate::geometry::Rect;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// GDI name such as `\\.\DISPLAY1`. Windows may renumber these, so it is
    /// for display only and never used to identify a monitor.
    pub name: String,
    pub bounds: Rect,
    /// `bounds` without the taskbar.
    pub work: Rect,
    pub dpi: u32,
    pub primary: bool,
}

impl Monitor {
    /// Offset between workspace and screen coordinates on this monitor.
    pub const fn workspace_origin(&self) -> (i32, i32) {
        (
            self.work.left - self.bounds.left,
            self.work.top - self.bounds.top,
        )
    }
}

/// Index of the monitor showing `point`, or `None` if it is off every screen.
pub fn monitor_at(monitors: &[Monitor], point: (i32, i32)) -> Option<usize> {
    monitors.iter().position(|m| m.bounds.contains(point))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn monitor(name: &str, bounds: Rect, dpi: u32, primary: bool) -> Monitor {
        let mut work = bounds;
        if primary {
            work.bottom -= 60;
        }
        Monitor {
            name: name.into(),
            bounds,
            work,
            dpi,
            primary,
        }
    }

    /// A 125% primary, a monitor on its left and a portrait one on its right.
    pub fn three_monitors() -> Vec<Monitor> {
        vec![
            monitor("1", Rect::from_xywh(0, 0, 2560, 1440), 120, true),
            monitor("2", Rect::from_xywh(-1920, 361, 1920, 1080), 96, false),
            monitor("3", Rect::from_xywh(2560, 289, 1080, 1920), 96, false),
        ]
    }

    #[test]
    fn finds_monitor_by_point() {
        let monitors = three_monitors();
        assert_eq!(monitor_at(&monitors, (0, 0)), Some(0));
        assert_eq!(monitor_at(&monitors, (-1, 500)), Some(1));
        assert_eq!(monitor_at(&monitors, (2560, 289)), Some(2));
        // The corner above the left monitor belongs to no screen.
        assert_eq!(monitor_at(&monitors, (-100, 100)), None);
    }

    #[test]
    fn workspace_origin_is_zero_for_bottom_taskbar() {
        assert_eq!(three_monitors()[0].workspace_origin(), (0, 0));
    }
}
