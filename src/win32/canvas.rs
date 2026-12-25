//! Draws a scene with Direct2D and DirectWrite.

use std::collections::HashMap;

use windows::Win32::Foundation::D2DERR_RECREATE_TARGET;
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_CUSTOM,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_LINE_JOIN_ROUND, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteTextFormat,
};
use windows::core::{BOOL, PCWSTR, Result, w};
use windows_numerics::Vector2;

use super::settings_window::SettingsWindow;
use crate::settings::scene::{Align, Area, Color, Scene, Shape};

/// The Windows 11 font, then the one older versions have. Both leave Thai to
/// the system, which picks Leelawadee UI.
const FONTS: [PCWSTR; 2] = [w!("Segoe UI Variable Text"), w!("Segoe UI")];

/// Size in tenths, bold, alignment, wrapping.
type FormatKey = (u32, bool, Align, bool);

pub struct Canvas {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    font: PCWSTR,
    dashes: ID2D1StrokeStyle,
    round: ID2D1StrokeStyle,
    formats: HashMap<FormatKey, IDWriteTextFormat>,
    /// Lost when the graphics driver restarts, and made again when needed.
    target: Option<ID2D1HwndRenderTarget>,
}

impl Canvas {
    pub fn new() -> Result<Self> {
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
        let write: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }?;
        let dashed = D2D1_STROKE_STYLE_PROPERTIES {
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            miterLimit: 10.0,
            ..Default::default()
        };
        let round = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            ..Default::default()
        };
        Ok(Self {
            font: installed_font(&write).unwrap_or(FONTS[1]),
            dashes: unsafe { factory.CreateStrokeStyle(&dashed, Some(&[3.0, 3.0])) }?,
            round: unsafe { factory.CreateStrokeStyle(&round, None) }?,
            factory,
            write,
            formats: HashMap::new(),
            target: None,
        })
    }

    pub fn draw(&mut self, window: &SettingsWindow, scene: &Scene, back: Color) -> Result<()> {
        let target = self.target(window)?;
        let brush = unsafe { target.CreateSolidColorBrush(&color(back), None) }?;
        unsafe {
            target.BeginDraw();
            target.Clear(Some(&color(back)));
        }
        let mut result = Ok(());
        for shape in &scene.shapes {
            result = result.and(self.shape(&target, &brush, shape));
        }
        // Always end what was begun, also after an error.
        let ended = unsafe { target.EndDraw(None, None) };
        if let Err(e) = &ended {
            self.target = None;
            if e.code() == D2DERR_RECREATE_TARGET {
                window.redraw();
                return result;
            }
        }
        result.and(ended)
    }

    fn target(&mut self, window: &SettingsWindow) -> Result<ID2D1HwndRenderTarget> {
        let (width, height) = window.pixel_size();
        let size = D2D_SIZE_U { width, height };
        let target = match self.target.take() {
            Some(target) => target,
            None => unsafe {
                self.factory.CreateHwndRenderTarget(
                    // The graphics driver would cost tens of megabytes, also after
                    // the window closes, and a still picture does not need it.
                    &D2D1_RENDER_TARGET_PROPERTIES {
                        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                        ..Default::default()
                    },
                    &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                        hwnd: window.hwnd(),
                        pixelSize: size,
                        ..Default::default()
                    },
                )
            }?,
        };
        let dpi = window.dpi() as f32;
        unsafe {
            if target.GetPixelSize() != size {
                target.Resize(&size)?;
            }
            // From here on every coordinate is in logical pixels.
            target.SetDpi(dpi, dpi);
        }
        self.target = Some(target.clone());
        Ok(target)
    }

    fn shape(
        &mut self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        shape: &Shape,
    ) -> Result<()> {
        match shape {
            Shape::Box {
                area,
                radius,
                fill,
                stroke,
            } => {
                let shape = D2D1_ROUNDED_RECT {
                    rect: rect(area),
                    radiusX: *radius,
                    radiusY: *radius,
                };
                if let Some(fill) = fill {
                    unsafe {
                        brush.SetColor(&color(*fill));
                        target.FillRoundedRectangle(&shape, brush);
                    }
                }
                if let Some(stroke) = stroke {
                    let style = stroke.dashed.then_some(&self.dashes);
                    unsafe {
                        brush.SetColor(&color(stroke.color));
                        target.DrawRoundedRectangle(&shape, brush, stroke.width, style);
                    }
                }
            }
            Shape::Text {
                area,
                text,
                size,
                bold,
                color: ink,
                align,
                wrap,
            } => {
                let format = self.format(*size, *bold, *align, *wrap)?;
                let text: Vec<u16> = text.encode_utf16().collect();
                unsafe {
                    brush.SetColor(&color(*ink));
                    target.DrawText(
                        &text,
                        &format,
                        &rect(area),
                        brush,
                        // Thai vowels and tone marks reach above and below the
                        // line, so only clip text that could run out sideways.
                        if *wrap {
                            D2D1_DRAW_TEXT_OPTIONS_CLIP
                        } else {
                            Default::default()
                        },
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }
            Shape::Path {
                points,
                color: ink,
                width,
            } => {
                unsafe { brush.SetColor(&color(*ink)) };
                for pair in points.windows(2) {
                    let [from, to] = [pair[0], pair[1]].map(|(x, y)| Vector2::new(x, y));
                    unsafe { target.DrawLine(from, to, brush, *width, &self.round) };
                }
            }
            Shape::Clip(area) => unsafe {
                target.PushAxisAlignedClip(&rect(area), D2D1_ANTIALIAS_MODE_ALIASED);
            },
            Shape::EndClip => unsafe { target.PopAxisAlignedClip() },
        }
        Ok(())
    }

    fn format(
        &mut self,
        size: f32,
        bold: bool,
        align: Align,
        wrap: bool,
    ) -> Result<IDWriteTextFormat> {
        let key = ((size * 10.0) as u32, bold, align, wrap);
        if let Some(format) = self.formats.get(&key) {
            return Ok(format.clone());
        }
        let weight = if bold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        let format = unsafe {
            let format = self.write.CreateTextFormat(
                self.font,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("th-TH"),
            )?;
            format.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if wrap {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            } else {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                let sign = self.write.CreateEllipsisTrimmingSign(&format)?;
                format.SetTrimming(&trimming, &sign)?;
            }
            format
        };
        self.formats.insert(key, format.clone());
        Ok(format)
    }
}

fn installed_font(write: &IDWriteFactory) -> Option<PCWSTR> {
    let mut fonts = None;
    unsafe { write.GetSystemFontCollection(&mut fonts, false) }.ok()?;
    let fonts = fonts?;
    FONTS.into_iter().find(|&name| {
        let (mut index, mut exists) = (0, BOOL(0));
        unsafe { fonts.FindFamilyName(name, &mut index, &mut exists) }.is_ok() && exists.as_bool()
    })
}

const fn rect(area: &Area) -> D2D_RECT_F {
    D2D_RECT_F {
        left: area.x,
        top: area.y,
        right: area.right(),
        bottom: area.bottom(),
    }
}

fn color(rgb: Color) -> D2D1_COLOR_F {
    let part = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a: 1.0,
    }
}
