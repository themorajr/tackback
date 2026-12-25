//! What tackback knows about the connected monitors.

use serde::{Deserialize, Serialize};

use crate::geometry::Rect;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// Maker and model from the monitor's EDID, such as `GSM-5BBF`. Empty when
    /// the monitor does not report one.
    pub id: String,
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

/// What makes a monitor the same one after a reboot. Two setups match only when
/// all of this matches for every monitor.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonitorKey {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub dpi: u32,
    pub primary: bool,
    pub id: String,
}

/// Identifies an arrangement of monitors, whatever order Windows lists them in.
pub fn fingerprint(monitors: &[Monitor]) -> Vec<MonitorKey> {
    let mut keys: Vec<_> = monitors
        .iter()
        .map(|m| MonitorKey {
            x: m.bounds.left,
            y: m.bounds.top,
            width: m.bounds.width(),
            height: m.bounds.height(),
            dpi: m.dpi,
            primary: m.primary,
            id: m.id.clone(),
        })
        .collect();
    keys.sort();
    keys
}

/// Decodes the EDID maker, three letters of five bits each in big-endian order,
/// and appends the model number.
pub fn edid_id(manufacturer: u16, product: u16) -> String {
    let packed = manufacturer.swap_bytes();
    let letter = |shift: u16| {
        let index = ((packed >> shift) & 0x1f) as u8;
        if (1..=26).contains(&index) {
            char::from(b'A' + index - 1)
        } else {
            '?'
        }
    };
    format!("{}{}{}-{product:04X}", letter(10), letter(5), letter(0))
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
            id: format!("TST-000{name}"),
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
    fn fingerprint_ignores_order_and_names() {
        let monitors = three_monitors();
        let mut shuffled = monitors.clone();
        shuffled.reverse();
        shuffled[0].name = r"\\.\DISPLAY9".into();
        assert_eq!(fingerprint(&monitors), fingerprint(&shuffled));
    }

    #[test]
    fn fingerprint_changes_with_the_setup() {
        let original = fingerprint(&three_monitors());
        assert_ne!(original, fingerprint(&three_monitors()[..2]));
        let edits: [fn(&mut Monitor); 4] = [
            |m| m.dpi = 144,
            |m| m.id = "OTH-0001".into(),
            |m| m.bounds.top += 1,
            |m| m.primary = !m.primary,
        ];
        for edit in edits {
            let mut monitors = three_monitors();
            edit(&mut monitors[1]);
            assert_ne!(original, fingerprint(&monitors));
        }
    }

    #[test]
    fn decodes_edid_maker() {
        // "GSM" is 0x1E6D, stored big-endian.
        assert_eq!(edid_id(0x6D1E, 0x5BBF), "GSM-5BBF");
        assert_eq!(edid_id(0, 1), "???-0001");
    }

    #[test]
    fn workspace_origin_is_zero_for_bottom_taskbar() {
        assert_eq!(three_monitors()[0].workspace_origin(), (0, 0));
    }
}
