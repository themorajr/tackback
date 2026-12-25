//! Tells an app's main window apart from its splash screens, overlays,
//! notifications and helper windows.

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

#[cfg(test)]
mod tests {
    use super::*;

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
