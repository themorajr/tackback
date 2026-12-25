//! Pure rectangle and coordinate math. Nothing here calls Win32.
//!
//! Two coordinate systems exist for top-level windows and must not be mixed:
//!
//! * **Screen** coordinates: physical pixels on the virtual screen, used by
//!   `GetWindowRect` and `SetWindowPos`. These are [`Rect`].
//! * **Workspace** coordinates: shifted by the taskbar when it sits at the top
//!   or left, used only by `Get/SetWindowPlacement`. These are [`WorkspaceRect`].

use std::fmt;

/// A rectangle in screen coordinates. Can be negative left of or above the
/// primary monitor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn from_xywh(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + width,
            bottom: y + height,
        }
    }

    pub const fn width(&self) -> i32 {
        self.right - self.left
    }

    pub const fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub const fn is_empty(&self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }

    pub const fn center(&self) -> (i32, i32) {
        (self.left + self.width() / 2, self.top + self.height() / 2)
    }

    pub const fn contains(&self, (x, y): (i32, i32)) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub const fn area(&self) -> i64 {
        self.width() as i64 * self.height() as i64
    }

    /// True when every edge is within `tolerance` pixels.
    pub const fn close_to(&self, other: &Rect, tolerance: i32) -> bool {
        (self.left - other.left).abs() <= tolerance
            && (self.top - other.top).abs() <= tolerance
            && (self.right - other.right).abs() <= tolerance
            && (self.bottom - other.bottom).abs() <= tolerance
    }

    /// The same size, or smaller if it does not fit, in the middle of `area`.
    pub fn centered_in(&self, area: &Rect) -> Self {
        let width = self.width().min(area.width());
        let height = self.height().min(area.height());
        Self::from_xywh(
            area.left + (area.width() - width) / 2,
            area.top + (area.height() - height) / 2,
            width,
            height,
        )
    }

    const fn shifted(&self, dx: i32, dy: i32) -> Self {
        Self {
            left: self.left + dx,
            top: self.top + dy,
            right: self.right + dx,
            bottom: self.bottom + dy,
        }
    }
}

impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{},{} {}x{}",
            self.left,
            self.top,
            self.width(),
            self.height()
        )
    }
}

/// A rectangle in workspace coordinates, as found in `WINDOWPLACEMENT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkspaceRect(pub Rect);

impl WorkspaceRect {
    /// `origin` is the monitor's work area origin minus its bounds origin.
    pub const fn from_screen(rect: Rect, origin: (i32, i32)) -> Self {
        Self(rect.shifted(-origin.0, -origin.1))
    }

    pub const fn to_screen(self, origin: (i32, i32)) -> Rect {
        self.0.shifted(origin.0, origin.1)
    }
}

/// Width of the invisible resize border on each side of a window: the gap
/// between what `GetWindowRect` reports and what the user sees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameInsets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl FrameInsets {
    /// Larger gaps than this are not a resize border, even at 300% scaling.
    const MAX_PLAUSIBLE: i32 = 40;

    /// Measures the gap between a window rectangle and its visible frame.
    /// Returns `None` when the two do not describe a normal window, for example
    /// while it is minimized.
    pub fn measure(window: &Rect, frame: &Rect) -> Option<Self> {
        let insets = Self {
            left: frame.left - window.left,
            top: frame.top - window.top,
            right: window.right - frame.right,
            bottom: window.bottom - frame.bottom,
        };
        let plausible = [insets.left, insets.top, insets.right, insets.bottom]
            .iter()
            .all(|side| (0..=Self::MAX_PLAUSIBLE).contains(side));
        (plausible && !frame.is_empty()).then_some(insets)
    }

    /// Visible frame to window rectangle, for `SetWindowPos`.
    pub const fn expand(&self, frame: &Rect) -> Rect {
        Rect {
            left: frame.left - self.left,
            top: frame.top - self.top,
            right: frame.right + self.right,
            bottom: frame.bottom + self.bottom,
        }
    }

    /// Window rectangle to visible frame.
    pub const fn shrink(&self, window: &Rect) -> Rect {
        Rect {
            left: window.left + self.left,
            top: window.top + self.top,
            right: window.right - self.right,
            bottom: window.bottom - self.bottom,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN11_100: FrameInsets = FrameInsets {
        left: 7,
        top: 0,
        right: 7,
        bottom: 7,
    };

    #[test]
    fn rect_handles_negative_coordinates() {
        let rect = Rect::from_xywh(-1920, 361, 1920, 1080);
        assert_eq!(rect.right, 0);
        assert_eq!(rect.center(), (-960, 901));
        assert!(rect.contains((-1920, 361)));
        assert!(!rect.contains((0, 361)));
        assert_eq!(rect.to_string(), "-1920,361 1920x1080");
    }

    #[test]
    fn close_to_checks_every_edge() {
        let rect = Rect::from_xywh(10, 10, 100, 100);
        assert!(rect.close_to(&Rect::from_xywh(12, 8, 100, 100), 2));
        assert!(!rect.close_to(&Rect::from_xywh(10, 10, 103, 100), 2));
    }

    #[test]
    fn insets_round_trip() {
        let frame = Rect::from_xywh(-1920, 361, 800, 600);
        let window = WIN11_100.expand(&frame);
        assert_eq!(window, Rect::from_xywh(-1927, 361, 814, 607));
        assert_eq!(WIN11_100.shrink(&window), frame);
        assert_eq!(FrameInsets::measure(&window, &frame), Some(WIN11_100));
    }

    #[test]
    fn insets_reject_unrelated_rects() {
        let frame = Rect::from_xywh(0, 0, 800, 600);
        let minimized = Rect::from_xywh(-32000, -32000, 160, 28);
        assert_eq!(FrameInsets::measure(&minimized, &frame), None);
        assert_eq!(
            FrameInsets::measure(&Rect::default(), &Rect::default()),
            None
        );
    }

    #[test]
    fn workspace_shift_for_top_taskbar() {
        let screen = Rect::from_xywh(100, 148, 800, 600);
        let workspace = WorkspaceRect::from_screen(screen, (0, 48));
        assert_eq!(workspace.0, Rect::from_xywh(100, 100, 800, 600));
        assert_eq!(workspace.to_screen((0, 48)), screen);
    }
}
