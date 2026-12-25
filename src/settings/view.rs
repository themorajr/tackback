//! Lays out the Settings window. Design: a fixed width, one screen at a time,
//! and only the list in the middle grows or scrolls.

use super::model::Model;
use super::scene::{Align, Area, Palette, Scene, Shape, Stroke, WHITE, area};
use super::ui::{Control, Shortcut, Ui, View};
use crate::geometry::Rect;
use crate::text::{self, Language};

pub const WIDTH: f32 = 480.0;
pub const HEIGHT: f32 = 700.0;
/// Below this the list has no room left.
pub const MIN_HEIGHT: f32 = 480.0;
pub const TITLE_BAR: f32 = 40.0;
/// Where the title bar stops and its buttons start.
pub const TITLE_BUTTONS: f32 = WIDTH - 92.0;
pub const ROW: f32 = 56.0;

const LEFT: f32 = 24.0;
const RIGHT: f32 = WIDTH - 24.0;
const INNER: f32 = RIGHT - LEFT;
/// Rows reach a bit further out, so that their content lines up with the rest.
const OUT: f32 = 10.0;
const PICK_ROW: f32 = 60.0;
const PAUSED: u32 = 0x7a7a7a;

const MINUS: &[&[(f32, f32)]] = &[&[(0.0, 5.0), (10.0, 5.0)]];
const PLUS: &[&[(f32, f32)]] = &[&[(0.0, 5.0), (10.0, 5.0)], &[(5.0, 0.0), (5.0, 10.0)]];
const CROSS: &[&[(f32, f32)]] = &[&[(0.0, 0.0), (10.0, 10.0)], &[(10.0, 0.0), (0.0, 10.0)]];
const CHEVRON: &[&[(f32, f32)]] = &[&[(1.0, 1.0), (7.0, 7.0), (1.0, 13.0)]];
const ARROW: &[&[(f32, f32)]] = &[
    &[(7.0, 1.0), (1.0, 7.0), (7.0, 13.0)],
    &[(1.0, 7.0), (17.0, 7.0)],
];
const TRASH: &[&[(f32, f32)]] = &[
    &[(3.0, 5.0), (15.0, 5.0)],
    &[(7.0, 5.0), (7.0, 3.0), (11.0, 3.0), (11.0, 5.0)],
    &[(4.5, 5.0), (5.2, 15.0), (12.8, 15.0), (13.5, 5.0)],
    &[(7.5, 8.0), (7.5, 12.0)],
    &[(10.5, 8.0), (10.5, 12.0)],
];

struct Painter<'a> {
    scene: Scene,
    ui: &'a Ui,
    model: &'a Model,
    colors: &'a Palette,
}

pub fn build(ui: &Ui, model: &Model, colors: &Palette) -> Scene {
    let mut painter = Painter {
        scene: Scene::default(),
        ui,
        model,
        colors,
    };
    match ui.view {
        View::Home => painter.home(),
        View::Pick => painter.pick(),
        View::Advanced => painter.advanced(),
    }
    painter.toast();
    painter.title_bar();
    painter.focus_ring();
    painter.scene
}

impl Painter<'_> {
    fn title_bar(&mut self) {
        let c = self.colors;
        let paused = !self.model.auto_restore;
        let icon = area(14.0, 12.0, 16.0, 16.0);
        let fill = if paused { PAUSED } else { c.accent };
        self.scene.fill(icon, 3.0, fill);
        // The same pin and pause marks as the tray icon.
        let bars: &[(f32, f32, f32, f32)] = if paused {
            &[(4.0, 4.0, 3.0, 8.0), (9.0, 4.0, 3.0, 8.0)]
        } else {
            &[
                (5.0, 2.0, 6.0, 2.0),
                (6.0, 4.0, 4.0, 3.0),
                (4.0, 7.0, 8.0, 2.0),
                (7.0, 9.0, 2.0, 5.0),
            ]
        };
        for (x, y, w, h) in bars {
            let bar = area(icon.x + x, icon.y + y, *w, *h);
            self.scene.fill(bar, 0.0, WHITE);
        }
        let title = area(40.0, 0.0, 200.0, TITLE_BAR);
        self.scene.text(title, text::APP, 13.0, c.ink);
        for (i, control, icon) in [
            (0.0, Control::Minimize, MINUS),
            (1.0, Control::Close, CROSS),
        ] {
            let button = area(TITLE_BUTTONS + i * 46.0, 0.0, 46.0, TITLE_BAR);
            self.icon_button(control, button, 0.0, icon, 10.0, 10.0, c.ink);
        }
    }

    fn home(&mut self) {
        let c = self.colors;
        let height = self.ui.height;
        self.map(area(LEFT, 48.0, INNER, 97.0));
        self.scene.styled(
            area(LEFT, 172.0, INNER, 22.0),
            &self.model.status,
            (14.0, false),
            c.soft,
            Align::Center,
        );
        let heading = area(LEFT, 204.0, INNER, 22.0);
        self.scene.styled(
            heading,
            text::PINNED_WINDOWS.get(),
            (15.0, true),
            c.ink,
            Align::Left,
        );

        let list = area(LEFT - OUT, 230.0, INNER + 2.0 * OUT, height - 220.0 - 230.0);
        if self.model.rows.is_empty() {
            self.empty(area(LEFT, list.y, INNER, list.h.min(160.0)));
        } else {
            self.list(list, self.model.rows.len(), ROW, Self::pin_row);
        }

        let half = (INNER - 10.0) / 2.0;
        let top = height - 208.0;
        let pin = area(LEFT, top, half, 44.0);
        self.scene.fill(pin, 6.0, c.main);
        self.button_text(pin, text::PIN_WINDOW.get(), c.on_main);
        self.scene.spot(Control::OpenPick, pin, 6.0);
        let restore = area(LEFT + half + 10.0, top, half, 44.0);
        let fill = self.is_hot(Control::Restore).then_some(c.hover);
        self.scene.outline(restore, 6.0, fill, c.border);
        self.button_text(restore, text::MENU_RESTORE.get(), c.ink);
        self.scene.spot(Control::Restore, restore, 6.0);

        self.divider(height - 150.0);
        let line = |bottom: f32| area(LEFT, height - bottom, INNER, 44.0);
        for (row, control, label, on) in [
            (
                line(144.0),
                Control::AutoRestore,
                text::MENU_AUTO.get(),
                self.model.auto_restore,
            ),
            (
                line(100.0),
                Control::Autostart,
                text::MENU_AUTOSTART.get(),
                self.model.autostart,
            ),
        ] {
            self.scene.text(row, label, 15.0, c.ink);
            self.switch(control, row.right() - 44.0, row.y, on);
        }
        let more = area(LEFT - OUT, height - 56.0, INNER + 2.0 * OUT, 44.0);
        self.hover_fill(Control::OpenAdvanced, more, 6.0);
        let label = area(LEFT, more.y, 200.0, more.h);
        self.scene.text(label, text::ADVANCED.get(), 15.0, c.ink);
        let icon = area(more.right() - 26.0, more.y + 15.0, 8.0, 14.0);
        self.scene.icon(icon, CHEVRON, c.ink, 1.5);
        self.scene.spot(Control::OpenAdvanced, more, 6.0);
    }

    /// The monitors in miniature, with every pinned window at its place.
    fn map(&mut self, space: Area) {
        let c = self.colors;
        let screens = &self.model.screens;
        let Some(all) = screens.iter().map(|s| s.bounds).reduce(|a, b| Rect {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        }) else {
            return;
        };
        let scale = (space.w / all.width() as f32).min(space.h / all.height() as f32);
        let origin = space.middle(all.width() as f32 * scale, all.height() as f32 * scale);
        let place = |r: &Rect| {
            area(
                origin.x + (r.left - all.left) as f32 * scale,
                origin.y + (r.top - all.top) as f32 * scale,
                r.width() as f32 * scale,
                r.height() as f32 * scale,
            )
        };

        for screen in screens {
            // A small gap, so that monitors side by side stay apart.
            let shape = place(&screen.bounds).grow(-0.5);
            self.scene.outline(shape, 5.0, Some(c.screen), c.border);
            let label = area(shape.x, space.bottom() + 2.0, shape.w, 18.0);
            self.scene
                .styled(label, &screen.label, (13.0, false), c.soft, Align::Center);
        }
        let hot = self.ui.hover.and_then(Control::row);
        for (i, row) in self.model.rows.iter().enumerate() {
            let Some(frame) = &row.frame else {
                continue;
            };
            let shape = place(frame).grow(-1.5);
            let on = row.enabled && self.model.auto_restore;
            let (fill, ink) = if on {
                (c.accent, WHITE)
            } else {
                (c.card, c.soft)
            };
            let stroke = if hot == Some(i) {
                Stroke {
                    color: c.ink,
                    width: 2.0,
                    dashed: false,
                }
            } else {
                Stroke {
                    color: if on { c.accent_line } else { c.off },
                    width: 1.0,
                    dashed: !on,
                }
            };
            self.scene.framed(shape, 3.0, Some(fill), stroke);
            // A cut-off name says less than its first letter.
            let fits = row.name.chars().count() as f32 * 7.5 <= shape.w - 4.0;
            let label = if fits {
                row.name.clone()
            } else {
                letter(&row.name)
            };
            self.scene
                .styled(shape, label, (13.0, true), ink, Align::Center);
        }
    }

    fn empty(&mut self, space: Area) {
        let c = self.colors;
        self.scene.framed(
            space,
            8.0,
            None,
            Stroke {
                color: c.border,
                width: 1.0,
                dashed: true,
            },
        );
        let middle = space.middle(INNER - 60.0, 72.0);
        let title = area(middle.x, middle.y, middle.w, 24.0);
        self.scene.styled(
            title,
            text::EMPTY_TITLE.get(),
            (15.0, false),
            c.ink,
            Align::Center,
        );
        let hint = area(middle.x, middle.y + 26.0, middle.w, 46.0);
        self.scene
            .paragraph(hint, text::EMPTY_HINT.get(), 14.0, c.soft, Align::Center);
    }

    /// Draws the rows that are in view, and a scroll bar if some are not.
    fn list(
        &mut self,
        space: Area,
        count: usize,
        row_height: f32,
        row: fn(&mut Self, usize, Area),
    ) {
        let content = count as f32 * row_height;
        self.scene.list = space;
        self.scene.max_scroll = (content - space.h).max(0.0);
        let scroll = self.ui.scroll.min(self.scene.max_scroll);
        self.scene.shapes.push(Shape::Clip(space));
        for i in 0..count {
            let y = space.y + i as f32 * row_height - scroll;
            row(self, i, area(space.x, y, space.w, row_height));
        }
        if self.scene.max_scroll > 0.0 {
            let length = space.h * space.h / content;
            let top = scroll / self.scene.max_scroll * (space.h - length);
            let thumb = area(space.right() - 3.0, space.y + top, 3.0, length);
            self.scene.fill(thumb, 1.5, self.colors.border);
        }
        self.scene.shapes.push(Shape::EndClip);
    }

    fn pin_row(&mut self, i: usize, row: Area) {
        let c = self.colors;
        let pin = &self.model.rows[i];
        if self.ui.hover.and_then(Control::row) == Some(i) {
            self.scene.fill(row, 6.0, c.hover);
        }
        self.names(row, &pin.name, &pin.place, row.right() - 112.0);
        let y = row.y + 6.0;
        self.switch(Control::Enabled(i), row.right() - 100.0, y, pin.enabled);
        let trash = area(row.right() - 44.0, y, 40.0, 44.0);
        // Darker than the row, which is highlighted already.
        if self.is_hot(Control::Unpin(i)) {
            self.scene.fill(trash, 6.0, c.line);
        }
        self.scene
            .icon(trash.middle(18.0, 18.0), TRASH, c.soft, 1.4);
        self.scene.spot(Control::Unpin(i), trash, 6.0);
    }

    fn pick(&mut self) {
        let c = self.colors;
        self.sub_title(text::PICK_TITLE.get());
        let hint = area(LEFT, 96.0, INNER, 22.0);
        self.scene.text(hint, text::PICK_HINT.get(), 14.0, c.soft);
        let height = self.ui.height;
        let list = area(LEFT - OUT, 130.0, INNER + 2.0 * OUT, height - 20.0 - 130.0);
        if self.model.open.is_empty() {
            let line = area(LEFT, 130.0, INNER, 44.0);
            self.scene
                .text(line, text::MENU_PIN_NOTHING.get(), 15.0, c.ink);
        }
        self.list(list, self.model.open.len(), PICK_ROW, |painter, i, row| {
            let c = painter.colors;
            let window = &painter.model.open[i];
            painter.hover_fill(Control::Window(i), row, 6.0);
            painter.names(row, &window.name, &window.place, row.right() - 130.0);
            let action = area(row.right() - 126.0, row.y, 116.0, row.h);
            let label = if window.pinned {
                text::PIN_AGAIN.get()
            } else {
                text::PIN.get()
            };
            painter
                .scene
                .styled(action, label, (14.0, true), c.link, Align::Right);
            painter.scene.spot(Control::Window(i), row, 6.0);
        });
    }

    fn advanced(&mut self) {
        let c = self.colors;
        self.sub_title(text::ADVANCED.get());
        for (y, shortcut, label, value) in [
            (
                100.0,
                Shortcut::Pin,
                text::PIN_HOTKEY.get(),
                &self.model.pin_hotkey,
            ),
            (
                160.0,
                Shortcut::Restore,
                text::RESTORE_HOTKEY.get(),
                &self.model.restore_hotkey,
            ),
        ] {
            let control = Control::Record(shortcut);
            let recording = self.ui.recording == Some(shortcut);
            let row = area(LEFT, y, INNER, 60.0);
            self.scene.text(row, label, 15.0, c.ink);
            let button = area(RIGHT - 176.0, y + 10.0, 176.0, 40.0);
            let fill = if self.is_hot(control) {
                c.hover
            } else {
                c.card
            };
            let line = if recording { c.accent } else { c.border };
            self.scene.outline(button, 6.0, Some(fill), line);
            let value = if recording {
                text::PRESS_KEYS.get()
            } else if value.is_empty() {
                text::NO_HOTKEY.get()
            } else {
                value
            };
            self.scene
                .styled(button, value, (14.0, false), c.ink, Align::Center);
            self.scene.spot(control, button, 6.0);
        }

        self.divider(228.0);
        self.setting(233.0, text::DELAY.get(), text::DELAY_HINT.get());
        let stepper = area(RIGHT - 164.0, 245.0, 164.0, 40.0);
        self.scene.outline(stepper, 6.0, Some(c.card), c.border);
        let less = area(stepper.x, stepper.y, 40.0, 40.0);
        let more = area(stepper.right() - 40.0, stepper.y, 40.0, 40.0);
        self.icon_button(Control::DelayLess, less, 6.0, MINUS, 10.0, 10.0, c.ink);
        self.icon_button(Control::DelayMore, more, 6.0, PLUS, 10.0, 10.0, c.ink);
        let seconds = text::seconds(self.model.restore_delay_ms);
        self.scene
            .styled(stepper, seconds, (14.0, false), c.ink, Align::Center);

        let check = self.model.verify_delay_ms;
        let shown = if check == 0 {
            super::SECOND_CHECK_MS
        } else {
            check
        };
        self.setting(
            301.0,
            text::SECOND_CHECK.get(),
            &text::second_check_hint(shown),
        );
        self.switch(Control::SecondCheck, RIGHT - 44.0, 311.0, check > 0);

        self.divider(373.0);
        let row = area(LEFT, 382.0, INNER, 40.0);
        self.scene.text(row, text::LANGUAGE, 15.0, c.ink);
        let choice = area(RIGHT - 176.0, row.y, 176.0, row.h);
        self.scene.outline(choice, 6.0, Some(c.card), c.border);
        for (x, language) in [
            (choice.x, Language::English),
            (choice.x + 88.0, Language::Thai),
        ] {
            let control = Control::Language(language);
            let half = area(x, choice.y, 88.0, choice.h);
            let ink = if self.model.language == language {
                self.scene.fill(half, 6.0, c.main);
                c.on_main
            } else {
                self.hover_fill(control, half, 6.0);
                c.ink
            };
            self.scene
                .styled(half, language.name(), (14.0, false), ink, Align::Center);
            self.scene.spot(control, half, 6.0);
        }

        let file = area(LEFT - OUT, 430.0, 176.0, 44.0);
        self.hover_fill(Control::OpenConfig, file, 6.0);
        self.button_text(file, text::MENU_CONFIG.get(), c.link);
        self.scene.spot(Control::OpenConfig, file, 6.0);
    }

    fn toast(&mut self) {
        let Some(toast) = &self.ui.toast else {
            return;
        };
        let c = self.colors;
        let bar = area(16.0, self.ui.height - 64.0, WIDTH - 32.0, 52.0);
        self.scene.fill(bar, 8.0, c.main);
        // Swallow clicks meant for what lies underneath.
        let close = area(bar.right() - 46.0, bar.y + 4.0, 40.0, 44.0);
        let undo = area(close.x - 72.0, close.y, 72.0, 44.0);
        let right = if toast.undo { undo.x } else { close.x };
        let message = area(bar.x + 16.0, bar.y, right - bar.x - 24.0, bar.h);
        self.scene
            .paragraph(message, &toast.text, 14.0, c.on_main, Align::Left);
        self.scene
            .spots
            .retain(|spot| spot.area.bottom() <= bar.y || spot.control.is_in_list());
        if toast.undo {
            self.button_text(undo, text::UNDO.get(), c.on_main);
            self.scene.spot(Control::Undo, undo, 6.0);
        }
        self.scene
            .icon(close.middle(10.0, 10.0), CROSS, c.on_main, 1.4);
        self.scene.spot(Control::CloseToast, close, 6.0);
    }

    fn focus_ring(&mut self) {
        let focused = self.ui.focus.filter(|_| self.ui.show_focus);
        let Some(spot) = focused
            .and_then(|control| self.scene.find(control))
            .copied()
        else {
            return;
        };
        let on_toast = matches!(spot.control, Control::Undo | Control::CloseToast);
        let color = if on_toast {
            self.colors.on_main
        } else {
            self.colors.ink
        };
        // Around the control as far as there is room, or just inside it.
        let edge = match spot.control {
            Control::Enabled(_) | Control::Unpin(_) => 2.0,
            Control::Window(_) | Control::Minimize | Control::Close => -2.0,
            _ if on_toast => -2.0,
            _ => 4.0,
        };
        let ring = spot.area.grow(edge);
        let clip = spot.control.is_in_list();
        if clip {
            let list = self.scene.list;
            self.scene.shapes.push(Shape::Clip(list));
        }
        let stroke = Stroke {
            color,
            width: 2.0,
            dashed: false,
        };
        self.scene.framed(ring, spot.radius + 2.0, None, stroke);
        if clip {
            self.scene.shapes.push(Shape::EndClip);
        }
    }

    fn sub_title(&mut self, title: &str) {
        let c = self.colors;
        let back = area(12.0, 48.0, 44.0, 44.0);
        self.icon_button(Control::Back, back, 6.0, ARROW, 18.0, 14.0, c.ink);
        let title_area = area(62.0, 48.0, RIGHT - 62.0, 44.0);
        self.scene
            .styled(title_area, title, (20.0, true), c.ink, Align::Left);
    }

    /// The tile with the first letter, the app name and the line below it.
    fn names(&mut self, row: Area, name: &str, place: &str, right: f32) {
        let c = self.colors;
        let tile = area(row.x + OUT, row.y + (row.h - 32.0) / 2.0, 32.0, 32.0);
        self.scene.outline(tile, 6.0, Some(c.card), c.line);
        self.scene
            .styled(tile, letter(name), (15.0, true), c.ink, Align::Center);
        let x = tile.right() + 12.0;
        let top = row.y + (row.h - 41.0) / 2.0;
        self.scene
            .text(area(x, top, right - x, 22.0), name, 15.0, c.ink);
        let below = area(x, top + 22.0, right - x, 19.0);
        self.scene.text(below, place, 13.0, c.soft);
    }

    fn setting(&mut self, y: f32, title: &str, hint: &str) {
        let c = self.colors;
        let width = INNER - 176.0;
        self.scene
            .text(area(LEFT, y + 11.0, width, 22.0), title, 15.0, c.ink);
        let wide = area(LEFT, y + 33.0, INNER - 56.0, 19.0);
        self.scene.text(wide, hint, 13.0, c.soft);
    }

    fn switch(&mut self, control: Control, x: f32, y: f32, on: bool) {
        let c = self.colors;
        let track = area(x + 2.0, y + 12.0, 40.0, 20.0);
        self.scene
            .fill(track, 10.0, if on { c.accent } else { c.off });
        let knob = if on { 23.0 } else { 3.0 };
        let knob = area(track.x + knob, track.y + 3.0, 14.0, 14.0);
        self.scene.fill(knob, 7.0, WHITE);
        self.scene.spot(control, area(x, y, 44.0, 44.0), 6.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn icon_button(
        &mut self,
        control: Control,
        button: Area,
        radius: f32,
        icon: &[&[(f32, f32)]],
        width: f32,
        height: f32,
        color: u32,
    ) {
        self.hover_fill(control, button, radius);
        self.scene
            .icon(button.middle(width, height), icon, color, 1.4);
        self.scene.spot(control, button, radius);
    }

    fn button_text(&mut self, button: Area, label: &str, color: u32) {
        self.scene
            .styled(button, label, (15.0, true), color, Align::Center);
    }

    fn divider(&mut self, y: f32) {
        self.scene
            .fill(area(LEFT, y, INNER, 1.0), 0.0, self.colors.line);
    }

    fn hover_fill(&mut self, control: Control, area: Area, radius: f32) {
        if self.is_hot(control) {
            self.scene.fill(area, radius, self.colors.hover);
        }
    }

    fn is_hot(&self, control: Control) -> bool {
        self.ui.hover == Some(control)
    }
}

fn letter(name: &str) -> String {
    name.chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default()
}
