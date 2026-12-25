//! Tells an app's main window apart from its splash screens, overlays,
//! notifications and helper windows, and finds the pin that belongs to it.

use crate::config::Pin;

/// The window properties the decision depends on, already read from Win32.
#[derive(Clone, Copy, Debug)]
pub struct WindowTraits {
    pub visible: bool,
    /// Hidden by the system: a suspended app or another virtual desktop.
    pub cloaked: bool,
    pub owned: bool,
    /// `WS_EX_APPWINDOW`: the app asks for a taskbar button.
    pub app_window: bool,
    pub tool_window: bool,
    pub no_activate: bool,
    pub has_title: bool,
    pub minimize_box: bool,
    pub resizable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowKind {
    Main,
    Hidden,
    Cloaked,
    /// Belongs to another window: a dialog or popup.
    Owned,
    ToolWindow,
    /// Never takes focus: an overlay or notification.
    Overlay,
    Untitled,
    /// Can be neither resized nor minimized: a splash screen or the desktop.
    Fixed,
}

impl WindowKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Hidden => "hidden",
            Self::Cloaked => "cloaked",
            Self::Owned => "owned",
            Self::ToolWindow => "tool window",
            Self::Overlay => "overlay",
            Self::Untitled => "untitled",
            Self::Fixed => "fixed size",
        }
    }
}

pub const fn classify(w: &WindowTraits) -> WindowKind {
    if !w.visible {
        WindowKind::Hidden
    } else if w.cloaked {
        WindowKind::Cloaked
    } else if w.tool_window {
        WindowKind::ToolWindow
    } else if w.owned && !w.app_window {
        WindowKind::Owned
    } else if w.no_activate && !w.app_window {
        WindowKind::Overlay
    } else if !w.has_title {
        WindowKind::Untitled
    } else if !w.minimize_box && !w.resizable {
        WindowKind::Fixed
    } else {
        WindowKind::Main
    }
}

/// What a pin is compared with.
#[derive(Clone, Copy, Debug)]
pub struct Subject<'a> {
    pub exe_name: &'a str,
    pub class: &'a str,
    pub title: &'a str,
}

fn matches(pin: &Pin, window: &Subject<'_>) -> bool {
    let contains = |part: &str| window.title.to_lowercase().contains(&part.to_lowercase());
    pin.exe_name.eq_ignore_ascii_case(window.exe_name)
        && pin
            .window_class
            .as_deref()
            .is_none_or(|pattern| glob(pattern, window.class))
        && pin.title_contains.as_deref().is_none_or(contains)
        && !pin.exclude_titles.iter().any(|part| contains(part))
}

/// A title is a stronger hint than a class, and a class than the exe alone.
fn specificity(pin: &Pin) -> u8 {
    u8::from(pin.title_contains.is_some()) * 2 + u8::from(pin.window_class.is_some())
}

/// The most specific pin for a window, the first one on a tie.
pub fn best_pin(pins: &[Pin], window: &Subject<'_>) -> Option<usize> {
    (0..pins.len())
        .filter(|&i| matches(&pins[i], window))
        .min_by_key(|&i| std::cmp::Reverse(specificity(&pins[i])))
}

/// Pairs each enabled pin with one window, as `(pin, window)` indexes. If
/// several windows fit a pin, the earliest in `windows` wins, so callers put
/// the likeliest main window first.
pub fn assign(pins: &[Pin], windows: &[Subject<'_>]) -> Vec<(usize, usize)> {
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (w, window) in windows.iter().enumerate() {
        if let Some(p) = best_pin(pins, window) {
            if pins[p].enabled && !pairs.iter().any(|&(taken, _)| taken == p) {
                pairs.push((p, w));
            }
        }
    }
    pairs
}

/// `*` matches any run of characters, everything else is literal.
fn glob(pattern: &str, text: &str) -> bool {
    let Some((prefix, rest)) = pattern.split_once('*') else {
        return pattern == text;
    };
    let Some(mut text) = text.strip_prefix(prefix) else {
        return false;
    };
    let mut parts: Vec<&str> = rest.split('*').collect();
    let suffix = parts.pop().unwrap_or_default();
    for part in parts {
        match text.find(part) {
            Some(at) => text = &text[at + part.len()..],
            None => return false,
        }
    }
    text.ends_with(suffix)
}

/// The class to save for a window. Some frameworks put a version or a random id
/// in the class, which would stop the pin from matching after an update.
pub fn class_pattern(class: &str) -> String {
    if let Some(rest) = class.strip_prefix("Qt") {
        let name = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        if name.len() < rest.len() {
            return format!("Qt*{name}");
        }
    }
    for prefix in ["HwndWrapper[", "WindowsForms10."] {
        if class.starts_with(prefix) {
            return format!("{prefix}*");
        }
    }
    class.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::restore::ShowState;

    const LINE: Subject<'static> = Subject {
        exe_name: "LINE.exe",
        class: "Qt663QWindowIcon",
        title: "LINE",
    };

    fn pin(class: Option<&str>, title: Option<&str>) -> Pin {
        Pin {
            exe_name: "line.EXE".into(),
            window_class: class.map(Into::into),
            title_contains: title.map(Into::into),
            exclude_titles: Vec::new(),
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            state: ShowState::Normal,
            restore_on_launch: true,
            enabled: true,
            pinned_at: "2026-12-25T08:30:00".parse().unwrap(),
        }
    }

    #[test]
    fn matches_on_every_given_field() {
        assert!(matches(&pin(None, None), &LINE));
        assert!(matches(&pin(Some("Qt*QWindowIcon"), Some("line")), &LINE));
        assert!(!matches(&pin(Some("Qt*QWindowTool"), None), &LINE));
        assert!(!matches(&pin(None, Some("call")), &LINE));
        let other_app = Subject {
            exe_name: "LINEcall.exe",
            ..LINE
        };
        assert!(!matches(&pin(None, None), &other_app));
        let mut excluded = pin(None, None);
        excluded.exclude_titles = vec!["other".into(), "LiNe".into()];
        assert!(!matches(&excluded, &LINE));
    }

    #[test]
    fn most_specific_pin_wins() {
        let pins = [
            pin(None, None),
            pin(Some("Qt*"), None),
            pin(None, Some("LINE")),
            pin(Some("Qt*"), Some("LINE")),
        ];
        assert_eq!(best_pin(&pins, &LINE), Some(3));
        assert_eq!(best_pin(&pins[..3], &LINE), Some(2));
        assert_eq!(best_pin(&pins[..2], &LINE), Some(1));
        assert_eq!(
            best_pin(&[pins[0].clone(), pins[0].clone()], &LINE),
            Some(0)
        );
        assert_eq!(best_pin(&[], &LINE), None);
    }

    #[test]
    fn assigns_one_window_per_pin() {
        let popout = Subject {
            title: "Call",
            ..LINE
        };
        let pins = [pin(None, None), pin(None, Some("Call"))];
        assert_eq!(assign(&pins, &[LINE, popout, LINE]), [(0, 0), (1, 1)]);

        // A disabled pin still claims its window instead of a vaguer one.
        let mut disabled = pins.clone();
        disabled[1].enabled = false;
        assert_eq!(assign(&disabled, &[popout]), []);
    }

    #[test]
    fn glob_patterns() {
        assert!(glob("abc", "abc") && !glob("abc", "abcd"));
        assert!(glob("*", "") && glob("a*", "a") && glob("*c", "abc"));
        assert!(glob("a*b*c", "a-b-b-c") && !glob("a*b*c", "a-c"));
        assert!(!glob("ab*ba", "aba"));
    }

    #[test]
    fn saved_class_survives_updates() {
        assert_eq!(class_pattern("Qt663QWindowIcon"), "Qt*QWindowIcon");
        assert!(glob("Qt*QWindowIcon", "Qt6100QWindowIcon"));
        assert_eq!(class_pattern("QtWidget"), "QtWidget");
        assert_eq!(class_pattern("Zed::Window"), "Zed::Window");
        assert_eq!(class_pattern("HwndWrapper[App;;1c9e]"), "HwndWrapper[*");
    }

    const MAIN: WindowTraits = WindowTraits {
        visible: true,
        cloaked: false,
        owned: false,
        app_window: false,
        tool_window: false,
        no_activate: false,
        has_title: true,
        minimize_box: true,
        resizable: true,
    };

    #[test]
    fn main_window() {
        assert_eq!(classify(&MAIN), WindowKind::Main);
        // Fixed-size apps such as Calculator-style tools can still minimize.
        let fixed_size_app = WindowTraits {
            resizable: false,
            ..MAIN
        };
        assert_eq!(classify(&fixed_size_app), WindowKind::Main);
    }

    #[test]
    fn everything_else_is_rejected() {
        let cases = [
            (
                WindowTraits {
                    visible: false,
                    ..MAIN
                },
                WindowKind::Hidden,
            ),
            (
                WindowTraits {
                    cloaked: true,
                    ..MAIN
                },
                WindowKind::Cloaked,
            ),
            (
                WindowTraits {
                    owned: true,
                    ..MAIN
                },
                WindowKind::Owned,
            ),
            (
                WindowTraits {
                    tool_window: true,
                    ..MAIN
                },
                WindowKind::ToolWindow,
            ),
            (
                WindowTraits {
                    no_activate: true,
                    ..MAIN
                },
                WindowKind::Overlay,
            ),
            (
                WindowTraits {
                    has_title: false,
                    ..MAIN
                },
                WindowKind::Untitled,
            ),
            (
                WindowTraits {
                    minimize_box: false,
                    resizable: false,
                    ..MAIN
                },
                WindowKind::Fixed,
            ),
        ];
        for (traits, expected) in cases {
            assert_eq!(classify(&traits), expected);
        }
    }

    #[test]
    fn app_window_style_overrides_owner() {
        let window = WindowTraits {
            owned: true,
            app_window: true,
            ..MAIN
        };
        assert_eq!(classify(&window), WindowKind::Main);
    }
}
