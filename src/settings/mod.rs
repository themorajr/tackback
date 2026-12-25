//! The Settings window: `model` holds the facts, `ui` reacts to input, `view`
//! lays it out as a `scene`, and this module connects them to a real window.

pub mod model;
pub mod scene;
pub mod ui;
mod view;

use model::Model;
use scene::{DARK, LIGHT};
use ui::{Action, Input, Ui};

use crate::logger;
use crate::win32::canvas::Canvas;
use crate::win32::settings_window::{SettingsWindow, WindowEvent, uses_dark_theme};

pub use view::{HEIGHT, MIN_HEIGHT, TITLE_BAR, TITLE_BUTTONS, WIDTH};

/// What turning the second check on sets it to.
pub const SECOND_CHECK_MS: u32 = 2000;

pub struct Settings {
    // Before `window`, which it draws on.
    canvas: Canvas,
    window: SettingsWindow,
    ui: Ui,
    model: Model,
    dark: bool,
}

impl Settings {
    pub fn open(model: Model) -> windows::core::Result<Self> {
        let window = SettingsWindow::create()?;
        let mut settings = Self {
            canvas: Canvas::new()?,
            ui: Ui::new(window.logical_height()),
            window,
            model,
            dark: uses_dark_theme(),
        };
        settings.window.set_dark(settings.dark);
        // Draw before showing, so it does not flash up empty.
        settings.paint();
        settings.window.show();
        Ok(settings)
    }

    pub fn show(&self) {
        self.window.show();
    }

    /// False while minimized, when nobody would see a message here.
    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    pub const fn model(&self) -> &Model {
        &self.model
    }

    /// Shows new facts. The list of open windows stays until it is set again.
    pub fn update(&mut self, model: Model) {
        let open = std::mem::take(&mut self.model.open);
        self.model = model;
        if self.model.open.is_empty() {
            self.model.open = open;
        }
        self.window.redraw();
    }

    pub fn toast(&mut self, text: &str, undo: bool) {
        self.ui.show_toast(text, undo);
        self.window.redraw();
    }

    pub fn hide_toast(&mut self) {
        self.ui.toast = None;
        self.window.redraw();
    }

    pub fn handle(&mut self, event: WindowEvent) -> Option<Action> {
        match event {
            WindowEvent::Paint => self.paint(),
            WindowEvent::Rescaled => {
                self.ui.height = self.window.logical_height();
                self.window.redraw();
            }
            WindowEvent::ThemeChanged => {
                self.dark = uses_dark_theme();
                self.window.set_dark(self.dark);
                self.window.redraw();
            }
            WindowEvent::Close => return Some(Action::Close),
            WindowEvent::Input(input) => return self.input(input),
        }
        None
    }

    fn input(&mut self, input: Input) -> Option<Action> {
        let before = self.ui.clone();
        let action = self.ui.handle(input, &self.model);
        self.window.set_recording(self.ui.recording.is_some());
        if self.ui != before {
            self.window.redraw();
        }
        if action == Some(Action::Minimize) {
            self.window.minimize();
            return None;
        }
        action
    }

    fn paint(&mut self) {
        let palette = if self.dark { &DARK } else { &LIGHT };
        let scene = view::build(&self.ui, &self.model, palette);
        if let Err(e) = self.canvas.draw(&self.window, &scene, palette.back) {
            logger::warning!("could not draw the settings window: {e}");
        }
    }
}
