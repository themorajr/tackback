//! What the Settings window looks like, as plain data. The window draws it
//! with Direct2D, tests read it.

use super::ui::Control;

/// A rectangle in logical pixels, 96 per inch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn area(x: f32, y: f32, w: f32, h: f32) -> Area {
    Area { x, y, w, h }
}

impl Area {
    pub const fn right(&self) -> f32 {
        self.x + self.w
    }

    pub const fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, (x, y): (f32, f32)) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    pub fn grow(&self, by: f32) -> Self {
        area(
            self.x - by,
            self.y - by,
            self.w + 2.0 * by,
            self.h + 2.0 * by,
        )
    }

    /// An area of this size in the middle.
    pub fn middle(&self, w: f32, h: f32) -> Self {
        area(
            self.x + (self.w - w) / 2.0,
            self.y + (self.h - h) / 2.0,
            w,
            h,
        )
    }
}

/// `0xRRGGBB`
pub type Color = u32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub back: Color,
    pub card: Color,
    pub ink: Color,
    pub soft: Color,
    pub line: Color,
    pub hover: Color,
    pub screen: Color,
    pub border: Color,
    pub main: Color,
    pub on_main: Color,
    pub off: Color,
    pub accent: Color,
    pub accent_line: Color,
    pub link: Color,
}

pub const LIGHT: Palette = Palette {
    back: 0xf7f7f6,
    card: 0xffffff,
    ink: 0x1b1b1b,
    soft: 0x5f5f5d,
    line: 0xe2e2df,
    hover: 0xececea,
    screen: 0xdcdcd8,
    border: 0xbdbdb8,
    main: 0x1b1b1b,
    on_main: 0xffffff,
    off: 0x7d7d7a,
    accent: 0xe5481d,
    accent_line: 0xb8360f,
    link: 0xb8360f,
};

pub const DARK: Palette = Palette {
    back: 0x202020,
    card: 0x2b2b2b,
    ink: 0xf5f5f5,
    soft: 0xb4b4b2,
    line: 0x3a3a3a,
    hover: 0x363636,
    screen: 0x3a3a3a,
    border: 0x5a5a5a,
    main: 0xf5f5f5,
    on_main: 0x1b1b1b,
    off: 0x8f8f8c,
    accent: 0xe5481d,
    accent_line: 0xb8360f,
    link: 0xff9470,
};

pub const WHITE: Color = 0xffffff;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f32,
    pub dashed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Box {
        area: Area,
        radius: f32,
        fill: Option<Color>,
        stroke: Option<Stroke>,
    },
    /// Vertically centered in `area`. Cut with an ellipsis unless it may wrap.
    Text {
        area: Area,
        text: String,
        size: f32,
        bold: bool,
        color: Color,
        align: Align,
        wrap: bool,
    },
    /// Connected lines, for the small icons.
    Path {
        points: Vec<(f32, f32)>,
        color: Color,
        width: f32,
    },
    /// Everything up to `EndClip` is only visible inside.
    Clip(Area),
    EndClip,
}

/// Something the user can click or reach with Tab.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub control: Control,
    pub area: Area,
    pub radius: f32,
}

#[derive(Debug, Default)]
pub struct Scene {
    pub shapes: Vec<Shape>,
    /// In Tab order. The last one wins where two overlap.
    pub spots: Vec<Spot>,
    /// How far the list can scroll.
    pub max_scroll: f32,
    /// The visible part of the list.
    pub list: Area,
}

impl Scene {
    pub fn fill(&mut self, area: Area, radius: f32, color: Color) {
        self.shapes.push(Shape::Box {
            area,
            radius,
            fill: Some(color),
            stroke: None,
        });
    }

    /// A one-pixel line just inside `area`.
    pub fn outline(&mut self, area: Area, radius: f32, fill: Option<Color>, color: Color) {
        self.framed(
            area,
            radius,
            fill,
            Stroke {
                color,
                width: 1.0,
                dashed: false,
            },
        );
    }

    pub fn framed(&mut self, area: Area, radius: f32, fill: Option<Color>, stroke: Stroke) {
        self.shapes.push(Shape::Box {
            area: area.grow(-stroke.width / 2.0),
            radius,
            fill,
            stroke: Some(stroke),
        });
    }

    pub fn text(&mut self, area: Area, text: impl Into<String>, size: f32, color: Color) {
        self.shapes.push(Shape::Text {
            area,
            text: text.into(),
            size,
            bold: false,
            color,
            align: Align::Left,
            wrap: false,
        });
    }

    pub fn styled(
        &mut self,
        area: Area,
        text: impl Into<String>,
        (size, bold): (f32, bool),
        color: Color,
        align: Align,
    ) {
        self.shapes.push(Shape::Text {
            area,
            text: text.into(),
            size,
            bold,
            color,
            align,
            wrap: false,
        });
    }

    /// Text that may take several lines.
    pub fn paragraph(
        &mut self,
        area: Area,
        text: impl Into<String>,
        size: f32,
        color: Color,
        align: Align,
    ) {
        self.shapes.push(Shape::Text {
            area,
            text: text.into(),
            size,
            bold: false,
            color,
            align,
            wrap: true,
        });
    }

    /// Lines given relative to the top left corner of `area`.
    pub fn icon(&mut self, area: Area, paths: &[&[(f32, f32)]], color: Color, width: f32) {
        for path in paths {
            self.shapes.push(Shape::Path {
                points: path.iter().map(|(x, y)| (area.x + x, area.y + y)).collect(),
                color,
                width,
            });
        }
    }

    pub fn spot(&mut self, control: Control, area: Area, radius: f32) {
        self.spots.push(Spot {
            control,
            area,
            radius,
        });
    }

    pub fn find(&self, control: Control) -> Option<&Spot> {
        self.spots.iter().find(|spot| spot.control == control)
    }

    pub fn at(&self, point: (f32, f32)) -> Option<Control> {
        self.spots
            .iter()
            .rev()
            .find(|spot| {
                let visible = !spot.control.is_in_list() || self.list.contains(point);
                visible && spot.area.contains(point)
            })
            .map(|spot| spot.control)
    }
}
