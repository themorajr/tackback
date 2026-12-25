//! How the Settings window reacts to the mouse and keyboard. Knows nothing of
//! Win32: input comes in, and what the user wants done comes out.

use super::model::Model;
use super::scene::Scene;
use super::view;
use crate::hotkey::Hotkey;
use crate::text::{self, Language};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Home,
    Pick,
    Advanced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    Pin,
    Restore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Minimize,
    Close,
    Enabled(usize),
    Unpin(usize),
    OpenPick,
    Restore,
    AutoRestore,
    Autostart,
    OpenAdvanced,
    Back,
    /// Index into the open windows.
    Window(usize),
    Record(Shortcut),
    DelayLess,
    DelayMore,
    SecondCheck,
    Language(Language),
    OpenConfig,
    Undo,
    CloseToast,
}

impl Control {
    /// Lies in the part that scrolls.
    pub const fn is_in_list(self) -> bool {
        matches!(self, Self::Enabled(_) | Self::Unpin(_) | Self::Window(_))
    }

    pub const fn row(self) -> Option<usize> {
        match self {
            Self::Enabled(i) | Self::Unpin(i) => Some(i),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    MouseMove(f32, f32),
    MouseLeave,
    MouseDown,
    MouseUp,
    /// In list rows, positive is up.
    Wheel(f32),
    Key {
        key: u32,
        modifiers: u32,
    },
    /// The window lost the focus.
    Blur,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Minimize,
    Close,
    /// List the open windows again.
    ListWindows,
    SetEnabled(usize, bool),
    Unpin(usize),
    PinWindow(isize),
    Restore,
    SetAutoRestore(bool),
    SetAutostart(bool),
    /// Free the shortcuts while the user types a new one, or claim them again.
    Record(bool),
    SetHotkey(Shortcut, Hotkey),
    SetRestoreDelay(u32),
    SetSecondCheck(bool),
    SetLanguage(Language),
    OpenConfig,
    Undo,
    CloseToast,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub text: String,
    pub undo: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ui {
    pub view: View,
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
    pub focus: Option<Control>,
    /// The focus ring only shows once the keyboard is in use.
    pub show_focus: bool,
    pub scroll: f32,
    pub recording: Option<Shortcut>,
    pub toast: Option<Toast>,
    pub height: f32,
}

const TAB: u32 = 0x09;
const ENTER: u32 = 0x0D;
const ESCAPE: u32 = 0x1B;
const SPACE: u32 = 0x20;
const SHIFT: u32 = crate::hotkey::SHIFT;
/// Shift, Ctrl, Alt, their left and right versions, and the Windows keys.
const MODIFIER_KEYS: [u32; 11] = [
    0x10, 0x11, 0x12, 0x5B, 0x5C, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5,
];

const DELAY_STEP: u32 = 500;
const DELAY_MAX: u32 = 10_000;

impl Ui {
    pub const fn new(height: f32) -> Self {
        Self {
            view: View::Home,
            hover: None,
            pressed: None,
            focus: None,
            show_focus: false,
            scroll: 0.0,
            recording: None,
            toast: None,
            height,
        }
    }

    pub fn show_toast(&mut self, text: impl Into<String>, undo: bool) {
        self.toast = Some(Toast {
            text: text.into(),
            undo,
        });
    }

    pub fn go(&mut self, view: View) {
        self.view = view;
        self.scroll = 0.0;
        self.focus = None;
        self.hover = None;
        self.pressed = None;
        self.recording = None;
    }

    pub fn handle(&mut self, input: Input, model: &Model) -> Option<Action> {
        let scene = view::build(self, model, &super::scene::LIGHT);
        self.scroll = self.scroll.clamp(0.0, scene.max_scroll);
        match input {
            Input::MouseMove(x, y) => self.hover = scene.at((x, y)),
            Input::MouseLeave => self.hover = None,
            Input::MouseDown => {
                self.pressed = self.hover;
                self.focus = self.hover;
                self.show_focus = false;
                let recorder = matches!(self.hover, Some(Control::Record(_)));
                if self.recording.is_some() && !recorder {
                    self.recording = None;
                    return Some(Action::Record(false));
                }
            }
            Input::MouseUp => {
                let pressed = self.pressed.take()?;
                if self.hover == Some(pressed) {
                    return self.activate(pressed, model);
                }
            }
            Input::Wheel(rows) => {
                self.scroll = (self.scroll - rows * view::ROW).clamp(0.0, scene.max_scroll);
                self.hover = None;
            }
            Input::Key { key, modifiers } => return self.key(key, modifiers, model, &scene),
            Input::Blur => {
                self.pressed = None;
                if self.recording.take().is_some() {
                    return Some(Action::Record(false));
                }
            }
        }
        None
    }

    fn key(&mut self, key: u32, modifiers: u32, model: &Model, scene: &Scene) -> Option<Action> {
        if let Some(shortcut) = self.recording {
            return self.record(shortcut, key, modifiers, model);
        }
        match key {
            TAB => self.move_focus(modifiers & SHIFT != 0, scene),
            ENTER | SPACE => {
                self.show_focus = true;
                return self.activate(self.focus?, model);
            }
            ESCAPE if self.view == View::Home => return Some(Action::Close),
            ESCAPE => self.go(View::Home),
            _ => {}
        }
        None
    }

    fn move_focus(&mut self, back: bool, scene: &Scene) {
        self.show_focus = true;
        let count = scene.spots.len();
        let now = self
            .focus
            .and_then(|focus| scene.spots.iter().position(|spot| spot.control == focus));
        let next = match (now, back) {
            (Some(i), false) => (i + 1) % count,
            (Some(i), true) => (i + count - 1) % count,
            (None, false) => 0,
            (None, true) => count - 1,
        };
        let spot = &scene.spots[next];
        self.focus = Some(spot.control);
        if spot.control.is_in_list() {
            let above = scene.list.y - spot.area.y;
            let below = spot.area.bottom() - scene.list.bottom();
            let scroll = self.scroll - above.max(0.0) + below.max(0.0);
            self.scroll = scroll.clamp(0.0, scene.max_scroll);
        }
    }

    fn record(
        &mut self,
        shortcut: Shortcut,
        key: u32,
        modifiers: u32,
        model: &Model,
    ) -> Option<Action> {
        if MODIFIER_KEYS.contains(&key) {
            return None;
        }
        if key == ESCAPE {
            self.recording = None;
            return Some(Action::Record(false));
        }
        let Some(hotkey) = Hotkey::new(modifiers, key) else {
            self.show_toast(text::HOTKEY_INVALID.get(), false);
            return None;
        };
        let other = match shortcut {
            Shortcut::Pin => &model.restore_hotkey,
            Shortcut::Restore => &model.pin_hotkey,
        };
        if other.parse() == Ok(hotkey) {
            self.show_toast(text::HOTKEY_TWICE.get(), false);
            return None;
        }
        self.recording = None;
        Some(Action::SetHotkey(shortcut, hotkey))
    }

    fn activate(&mut self, control: Control, model: &Model) -> Option<Action> {
        Some(match control {
            Control::Minimize => Action::Minimize,
            Control::Close => Action::Close,
            Control::Enabled(i) => Action::SetEnabled(i, !model.rows.get(i)?.enabled),
            Control::Unpin(i) => {
                self.focus = None;
                Action::Unpin(i)
            }
            Control::OpenPick => {
                self.go(View::Pick);
                Action::ListWindows
            }
            Control::Restore => Action::Restore,
            Control::AutoRestore => Action::SetAutoRestore(!model.auto_restore),
            Control::Autostart => Action::SetAutostart(!model.autostart),
            Control::OpenAdvanced => {
                self.go(View::Advanced);
                return None;
            }
            Control::Back => {
                let recording = self.recording.is_some();
                self.go(View::Home);
                return recording.then_some(Action::Record(false));
            }
            Control::Window(i) => {
                let id = model.open.get(i)?.id;
                self.go(View::Home);
                Action::PinWindow(id)
            }
            Control::Record(shortcut) => {
                let start = self.recording != Some(shortcut);
                self.recording = start.then_some(shortcut);
                Action::Record(start)
            }
            Control::DelayLess => {
                let less = model.restore_delay_ms.saturating_sub(DELAY_STEP);
                Action::SetRestoreDelay(less.max(DELAY_STEP))
            }
            Control::DelayMore => {
                let more = model.restore_delay_ms.saturating_add(DELAY_STEP);
                // A longer delay from the file stays as it is.
                Action::SetRestoreDelay(more.min(DELAY_MAX.max(model.restore_delay_ms)))
            }
            Control::SecondCheck => Action::SetSecondCheck(model.verify_delay_ms == 0),
            Control::Language(language) => Action::SetLanguage(language),
            Control::OpenConfig => Action::OpenConfig,
            Control::Undo => {
                self.toast = None;
                Action::Undo
            }
            Control::CloseToast => {
                self.toast = None;
                Action::CloseToast
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::OpenWindow;
    use super::super::model::tests::config;
    use super::super::scene::LIGHT;
    use super::*;
    use crate::hotkey::{ALT, CTRL};
    use crate::topology::tests::three_monitors;

    fn model() -> Model {
        let mut model = Model::new(&config(), &three_monitors(), false);
        model.open = (0..12)
            .map(|i| OpenWindow {
                id: 100 + i,
                name: format!("App {i}"),
                place: String::new(),
                pinned: false,
            })
            .collect();
        model
    }

    fn click(ui: &mut Ui, model: &Model, control: Control) -> Option<Action> {
        let scene = view::build(ui, model, &LIGHT);
        let spot = scene
            .find(control)
            .unwrap_or_else(|| panic!("no {control:?}"));
        let middle = spot.area.middle(0.0, 0.0);
        ui.handle(Input::MouseMove(middle.x, middle.y), model);
        assert_eq!(ui.hover, Some(control));
        ui.handle(Input::MouseDown, model);
        ui.handle(Input::MouseUp, model)
    }

    fn key(ui: &mut Ui, model: &Model, key: u32, modifiers: u32) -> Option<Action> {
        ui.handle(Input::Key { key, modifiers }, model)
    }

    #[test]
    fn every_control_on_every_view_can_be_clicked() {
        let model = model();
        for view in [View::Home, View::Pick, View::Advanced] {
            for height in [560.0, 700.0] {
                let mut ui = Ui::new(height);
                ui.view = view;
                let scene = view::build(&ui, &model, &LIGHT);
                assert!(scene.spots.len() > 4);
                for spot in &scene.spots {
                    let point = spot.area.middle(0.0, 0.0);
                    let hidden =
                        spot.control.is_in_list() && !scene.list.contains((point.x, point.y));
                    assert!(spot.area.x >= 0.0 && spot.area.right() <= view::WIDTH);
                    assert!(hidden || spot.area.bottom() <= height, "{spot:?}");
                    assert!(hidden || scene.at((point.x, point.y)) == Some(spot.control));
                }
            }
        }
    }

    #[test]
    fn home_actions() {
        let model = model();
        let mut ui = Ui::new(700.0);
        let mut click = |control| click(&mut ui, &model, control);
        assert_eq!(
            click(Control::Enabled(1)),
            Some(Action::SetEnabled(1, false))
        );
        assert_eq!(click(Control::Unpin(0)), Some(Action::Unpin(0)));
        assert_eq!(click(Control::Restore), Some(Action::Restore));
        assert_eq!(
            click(Control::AutoRestore),
            Some(Action::SetAutoRestore(false))
        );
        assert_eq!(click(Control::Autostart), Some(Action::SetAutostart(true)));
        assert_eq!(click(Control::OpenPick), Some(Action::ListWindows));
        assert_eq!(click(Control::Window(2)), Some(Action::PinWindow(102)));
        assert_eq!(ui.view, View::Home);
    }

    #[test]
    fn letting_go_elsewhere_cancels_a_click() {
        let model = model();
        let mut ui = Ui::new(700.0);
        ui.hover = Some(Control::Unpin(0));
        ui.handle(Input::MouseDown, &model);
        ui.handle(Input::MouseMove(1.0, 1.0), &model);
        assert_eq!(ui.handle(Input::MouseUp, &model), None);
    }

    #[test]
    fn keyboard_only() {
        let model = model();
        let mut ui = Ui::new(700.0);
        key(&mut ui, &model, TAB, 0);
        assert_eq!(ui.focus, Some(Control::Enabled(0)));
        assert!(ui.show_focus);
        assert_eq!(
            key(&mut ui, &model, SPACE, 0),
            Some(Action::SetEnabled(0, false))
        );
        key(&mut ui, &model, TAB, SHIFT);
        assert_eq!(ui.focus, Some(Control::Close));

        ui.go(View::Pick);
        for _ in 0..13 {
            key(&mut ui, &model, TAB, 0);
        }
        assert_eq!(ui.focus, Some(Control::Window(11)));
        let scene = view::build(&ui, &model, &LIGHT);
        let last = scene.find(Control::Window(11)).unwrap();
        assert!(
            last.area.bottom() <= scene.list.bottom() + 0.5,
            "scrolled into view"
        );

        assert_eq!(key(&mut ui, &model, ESCAPE, 0), None);
        assert_eq!(ui.view, View::Home);
        assert_eq!(key(&mut ui, &model, ESCAPE, 0), Some(Action::Close));
    }

    #[test]
    fn recording_a_shortcut() {
        let model = model();
        let mut ui = Ui::new(700.0);
        ui.go(View::Advanced);
        let record = Control::Record(Shortcut::Pin);
        assert_eq!(click(&mut ui, &model, record), Some(Action::Record(true)));
        // Holding the modifiers, a plain letter, and the other shortcut.
        assert_eq!(key(&mut ui, &model, 0x11, CTRL), None);
        assert_eq!(key(&mut ui, &model, 0x51, 0), None);
        assert_eq!(ui.toast.as_ref().unwrap().text, text::HOTKEY_INVALID.get());
        assert_eq!(key(&mut ui, &model, 0x52, CTRL | ALT | SHIFT), None);
        assert_eq!(ui.toast.as_ref().unwrap().text, text::HOTKEY_TWICE.get());
        assert_eq!(ui.recording, Some(Shortcut::Pin));

        let hotkey = Hotkey::new(CTRL | ALT, 0x51).unwrap();
        let action = key(&mut ui, &model, 0x51, CTRL | ALT);
        assert_eq!(action, Some(Action::SetHotkey(Shortcut::Pin, hotkey)));
        assert_eq!(ui.recording, None);

        click(&mut ui, &model, record);
        assert_eq!(ui.handle(Input::Blur, &model), Some(Action::Record(false)));
    }

    #[test]
    fn choosing_a_language() {
        let model = model();
        let mut ui = Ui::new(view::MIN_HEIGHT);
        ui.go(View::Advanced);
        let scene = view::build(&ui, &model, &LIGHT);
        let lowest = scene.find(Control::OpenConfig).unwrap().area.bottom();
        assert!(lowest <= view::MIN_HEIGHT, "fits a small screen");
        for language in [Language::Thai, Language::English] {
            let action = click(&mut ui, &model, Control::Language(language));
            assert_eq!(action, Some(Action::SetLanguage(language)));
        }
    }

    #[test]
    fn delay_stays_in_range() {
        let mut model = model();
        let mut ui = Ui::new(700.0);
        ui.go(View::Advanced);
        for (now, less, more) in [
            (500, 500, 1000),
            (2500, 2000, 3000),
            (10_000, 9500, 10_000),
            (20_000, 19_500, 20_000),
        ] {
            model.restore_delay_ms = now;
            let action = click(&mut ui, &model, Control::DelayLess);
            assert_eq!(action, Some(Action::SetRestoreDelay(less)));
            let action = click(&mut ui, &model, Control::DelayMore);
            assert_eq!(action, Some(Action::SetRestoreDelay(more)));
        }
    }
}
