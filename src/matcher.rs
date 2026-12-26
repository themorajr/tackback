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
    /// A chat in a window of its own.
    Chat,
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
            Self::Chat => "chat",
        }
    }
}

pub fn classify(w: &WindowTraits, subject: &Subject<'_>) -> WindowKind {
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
    } else if is_line_chat(subject) {
        WindowKind::Chat
    } else {
        WindowKind::Main
    }
}

/// LINE's chat windows have the class and styles of its main window, and may be
/// all that is open, because LINE destroys the main window when it goes to the
/// tray. Only the title tells them apart.
fn is_line_chat(window: &Subject<'_>) -> bool {
    window.exe_name.eq_ignore_ascii_case("LINE.exe") && window.title != "LINE"
}

/// What a pin is compared with.
#[derive(Clone, Copy, Debug)]
pub struct Subject<'a> {
    pub exe_name: &'a str,
    pub class: &'a str,
    pub title: &'a str,
}

/// Discord ships two clients under one exe name, and which of them starts can
/// change from one day to the next.
const DISCORD_CLASSES: [&str; 2] = ["Zed::Window", "Chrome_WidgetWin_1"];

/// How well a pin fits a window, `None` if it does not. A title is a stronger
/// hint than a class, and a class than the exe alone.
fn fit(pin: &Pin, window: &Subject<'_>) -> Option<u8> {
    let contains = |part: &str| window.title.to_lowercase().contains(&part.to_lowercase());
    if !pin.exe_name.eq_ignore_ascii_case(window.exe_name)
        || pin.exclude_titles.iter().any(|part| contains(part))
    {
        return None;
    }
    let title = match &pin.title_contains {
        Some(part) if contains(part) => 3,
        Some(_) => return None,
        None => 0,
    };
    let class = match &pin.window_class {
        Some(pattern) if glob(pattern, window.class) => 2,
        Some(pattern) if is_other_discord(pattern, window) => 1,
        Some(_) => return None,
        None => 0,
    };
    Some(title + class)
}

fn is_other_discord(pattern: &str, window: &Subject<'_>) -> bool {
    window.exe_name.eq_ignore_ascii_case("Discord.exe")
        && DISCORD_CLASSES.contains(&pattern)
        && DISCORD_CLASSES.contains(&window.class)
}

/// The most specific pin for a window, the first one on a tie.
pub fn best_pin(pins: &[Pin], window: &Subject<'_>) -> Option<usize> {
    pins.iter()
        .enumerate()
        .filter_map(|(i, pin)| Some((fit(pin, window)?, i)))
        .min_by_key(|&(fit, _)| std::cmp::Reverse(fit))
        .map(|(_, i)| i)
}

/// Some splash screens have the class and title of a main window. Unlike one,
/// they are a fraction of the pinned size and cannot be resized.
pub const fn is_splash(resizable: bool, area: i64, pinned_area: i64) -> bool {
    !resizable && area < pinned_area / 5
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

    fn fits(pin: &Pin, window: &Subject<'_>) -> bool {
        fit(pin, window).is_some()
    }

    #[test]
    fn matches_on_every_given_field() {
        assert!(fits(&pin(None, None), &LINE));
        assert!(fits(&pin(Some("Qt*QWindowIcon"), Some("line")), &LINE));
        assert!(!fits(&pin(Some("Qt*QWindowTool"), None), &LINE));
        assert!(!fits(&pin(None, Some("call")), &LINE));
        let other_app = Subject {
            exe_name: "LINEcall.exe",
            ..LINE
        };
        assert!(!fits(&pin(None, None), &other_app));
        let mut excluded = pin(None, None);
        excluded.exclude_titles = vec!["other".into(), "LiNe".into()];
        assert!(!fits(&excluded, &LINE));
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
    fn one_pin_covers_both_discord_clients() {
        let discord = |class| Subject {
            exe_name: "Discord.exe",
            class,
            title: "Discord",
        };
        let [new, old] = DISCORD_CLASSES.map(discord);
        let pins = DISCORD_CLASSES.map(|class| Pin {
            exe_name: "discord.exe".into(),
            ..pin(Some(class), None)
        });
        assert_eq!(best_pin(&pins[..1], &old), Some(0));
        assert_eq!(best_pin(&pins[1..], &new), Some(0));
        // With a pin of its own, each client keeps to that.
        assert_eq!(best_pin(&pins, &new), Some(0));
        assert_eq!(best_pin(&pins, &old), Some(1));

        assert!(!fits(&pins[0], &discord("Chrome_WidgetWin_0")));
        let other_app = Subject {
            exe_name: "LINE.exe",
            ..old
        };
        assert!(!fits(&pin(Some("Zed::Window"), None), &other_app));
    }

    #[test]
    fn splash_screens() {
        let pinned = 1080 * 960;
        assert!(is_splash(false, 300 * 300, pinned));
        assert!(!is_splash(true, 300 * 300, pinned));
        // A fixed-size app on a monitor with half the scale.
        assert!(!is_splash(false, 540 * 480, pinned));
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
        assert_eq!(classify(&MAIN, &LINE), WindowKind::Main);
        // Fixed-size apps such as Calculator-style tools can still minimize.
        let fixed_size_app = WindowTraits {
            resizable: false,
            ..MAIN
        };
        assert_eq!(classify(&fixed_size_app, &LINE), WindowKind::Main);
    }

    #[test]
    fn line_chats_are_not_the_main_window() {
        for title in ["Mom", "LINE Pay", "line"] {
            let chat = Subject { title, ..LINE };
            assert_eq!(classify(&MAIN, &chat), WindowKind::Chat);
            let other_app = Subject {
                exe_name: "Discord.exe",
                ..chat
            };
            assert_eq!(classify(&MAIN, &other_app), WindowKind::Main);
        }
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
            assert_eq!(classify(&traits, &LINE), expected);
        }
    }

    #[test]
    fn app_window_style_overrides_owner() {
        let window = WindowTraits {
            owned: true,
            app_window: true,
            ..MAIN
        };
        assert_eq!(classify(&window, &LINE), WindowKind::Main);
    }
}
