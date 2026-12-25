//! The facts the Settings window shows, taken from the config and Windows.

use crate::config::{Config, Pin, Profile};
use crate::geometry::Rect;
use crate::matcher::best_pin;
use crate::restore::{ShowState, Target};
use crate::text::{self, Language};
use crate::topology::{Monitor, monitor_at};
use crate::win32::window::WindowInfo;

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub screens: Vec<Screen>,
    pub rows: Vec<Row>,
    pub status: String,
    pub language: Language,
    pub auto_restore: bool,
    pub autostart: bool,
    pub pin_hotkey: String,
    pub restore_hotkey: String,
    pub restore_delay_ms: u32,
    pub verify_delay_ms: u32,
    /// Filled while the user picks a window.
    pub open: Vec<OpenWindow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub label: String,
    pub bounds: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub place: String,
    pub enabled: bool,
    /// Where to draw it on the map, if it belongs to the connected monitors.
    pub frame: Option<Rect>,
    /// Which entry of the config this is.
    pub profile: usize,
    pub pin: Pin,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenWindow {
    pub id: isize,
    pub name: String,
    pub place: String,
    pub pinned: bool,
}

impl Model {
    pub fn new(config: &Config, monitors: &[Monitor], autostart: bool) -> Self {
        let settings = &config.settings;
        let current = config.profile(monitors);
        // With other monitors than when pinning, show those pins anyway, so
        // they do not look lost.
        let shown = current.or_else(|| config.profiles.iter().rev().find(|p| !p.pins.is_empty()));
        let matches = current.is_some() || shown.is_none();
        let rows = shown.map_or(Vec::new(), |profile| {
            rows(config, profile, monitors, current.is_some())
        });
        let status = if !matches {
            text::status_mismatch(monitors.len())
        } else if rows.is_empty() {
            text::status_found(monitors.len())
        } else if settings.auto_restore {
            text::status_ready(monitors.len())
        } else {
            text::STATUS_PAUSED.get().into()
        };
        Self {
            screens: monitors
                .iter()
                .enumerate()
                .map(|(i, m)| Screen {
                    label: number(monitors, i),
                    bounds: m.bounds,
                })
                .collect(),
            rows,
            status,
            language: settings.language,
            auto_restore: settings.auto_restore,
            autostart,
            pin_hotkey: settings.hotkeys.pin.clone(),
            restore_hotkey: settings.hotkeys.restore.clone(),
            restore_delay_ms: settings.restore_delay_ms,
            verify_delay_ms: settings.verify_delay_ms,
            open: Vec::new(),
        }
    }

    /// Lists windows to pick from, those not pinned yet first.
    pub fn set_open(&mut self, config: &Config, monitors: &[Monitor], windows: &[WindowInfo]) {
        let pins = config.profile(monitors).map_or(&[][..], |p| &p.pins);
        self.open = windows
            .iter()
            .filter(|w| w.exe_path.is_some())
            .map(|w| {
                let target = Target {
                    frame: w.placement.frame(),
                    state: w.placement.state,
                };
                OpenWindow {
                    id: w.hwnd.0 as isize,
                    name: text::app_name(w.exe_name()).into(),
                    place: place(&target, monitors),
                    pinned: best_pin(pins, &w.subject()).is_some(),
                }
            })
            .collect();
        self.open.sort_by_key(|w| w.pinned);
    }
}

fn rows(config: &Config, profile: &Profile, monitors: &[Monitor], current: bool) -> Vec<Row> {
    let index = config
        .profiles
        .iter()
        .position(|p| std::ptr::eq(p, profile))
        .unwrap_or_default();
    profile
        .pins
        .iter()
        .map(|pin| {
            let target = pin.target();
            Row {
                name: text::app_name(&pin.exe_name).into(),
                place: if current {
                    place(&target, monitors)
                } else {
                    size(&target)
                },
                enabled: pin.enabled,
                frame: current.then(|| map_frame(&target, monitors)),
                profile: index,
                pin: pin.clone(),
            }
        })
        .collect()
}

/// A maximized window covers its monitor, whatever size it has otherwise.
fn map_frame(target: &Target, monitors: &[Monitor]) -> Rect {
    match monitor_at(monitors, target.frame.center()) {
        Some(i) if target.state == ShowState::Maximized => monitors[i].work,
        _ => target.frame,
    }
}

fn size(target: &Target) -> String {
    match target.state {
        ShowState::Normal => format!("{} × {}", target.frame.width(), target.frame.height()),
        ShowState::Maximized => text::MAXIMIZED.get().into(),
        ShowState::Minimized => text::MINIMIZED.get().into(),
    }
}

fn place(target: &Target, monitors: &[Monitor]) -> String {
    match monitor_at(monitors, target.frame.center()) {
        Some(i) => {
            let monitor = text::on_monitor(&number(monitors, i));
            format!("{monitor} · {}", size(target))
        }
        None => format!("{} · {}", text::OFF_SCREEN.get(), size(target)),
    }
}

/// The number Windows gives a monitor in its own settings. Those come from the
/// display name, which can also count monitors that are long gone. Then the
/// position in the list has to do.
fn number(monitors: &[Monitor], index: usize) -> String {
    let named = |m: &Monitor| -> Option<usize> {
        m.name
            .strip_prefix(r"\\.\DISPLAY")?
            .parse()
            .ok()
            .filter(|n| (1..=monitors.len()).contains(n))
    };
    let usable = monitors.iter().all(|m| named(m).is_some());
    let number = if usable {
        named(&monitors[index])
    } else {
        None
    };
    number.unwrap_or(index + 1).to_string()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::config::Pinned;
    use crate::matcher::Subject;
    use crate::topology::tests::three_monitors;

    pub fn config() -> Config {
        let mut config = Config::default();
        for (exe_name, x, state) in [
            ("Discord.exe", 2560, ShowState::Normal),
            ("LINE.exe", -1900, ShowState::Maximized),
        ] {
            let window = Subject {
                exe_name,
                class: "Main",
                title: "",
            };
            let target = Target {
                frame: Rect::from_xywh(x, 400, 900, 600),
                state,
            };
            let now = "2026-12-25T08:30:00".parse().unwrap();
            let result = config
                .profile_or_new(&three_monitors())
                .pin(&window, &target, now);
            assert_eq!(result, Pinned::Added);
        }
        config
    }

    #[test]
    fn rows_say_where_windows_belong() {
        let monitors = three_monitors();
        let model = Model::new(&config(), &monitors, true);
        assert_eq!(model.rows.len(), 2);
        assert!(
            model.rows[0].place.ends_with("900 × 600"),
            "{}",
            model.rows[0].place
        );
        assert!(model.rows[1].place.ends_with(text::MAXIMIZED.get()));
        let left = monitors.iter().find(|m| m.bounds.left < 0).unwrap();
        assert_eq!(model.rows[1].frame, Some(left.work));
        assert_eq!(model.status, text::status_ready(3));
    }

    #[test]
    fn other_monitors_show_the_pins_but_not_on_the_map() {
        let model = Model::new(&config(), &three_monitors()[..1], false);
        assert_eq!(model.rows.len(), 2);
        assert!(model.rows.iter().all(|row| row.frame.is_none()));
        assert_eq!(model.rows[0].place, "900 × 600");
        assert_eq!(model.status, text::status_mismatch(1));
    }

    #[test]
    fn nothing_pinned() {
        let model = Model::new(&Config::default(), &three_monitors(), false);
        assert!(model.rows.is_empty());
        assert_eq!(model.status, text::status_found(3));
    }

    #[test]
    fn monitor_numbers_fall_back_to_the_order() {
        let mut monitors = three_monitors();
        for (m, n) in monitors.iter_mut().zip([2, 1, 3]) {
            m.name = format!(r"\\.\DISPLAY{n}");
        }
        assert_eq!(number(&monitors, 0), "2");
        monitors[2].name = r"\\.\DISPLAY17".into();
        assert_eq!(number(&monitors, 0), "1");
    }
}
