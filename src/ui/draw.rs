//! Тонкая обёртка над Direct2D и DirectWrite: всё в логических пикселях.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{HSTRING, Result, w};
use windows_numerics::Vector2;

use super::theme::mix;

pub use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F as Color;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn grow(self, d: f32) -> Self {
        rect(self.x - d, self.y - d, self.w + d * 2.0, self.h + d * 2.0)
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() }
    }
    fn rounded(self, r: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT { rect: self.d2d(), radiusX: r, radiusY: r }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub struct Style {
    pub size: f32,
    pub color: Color,
    pub semi: bool,
    pub align: Align,
    /// Переносить по словам и прижимать к верху; иначе одна строка по центру высоты.
    pub wrap: bool,
}

pub fn style(size: f32, color: Color) -> Style {
    Style { size, color, semi: false, align: Align::Left, wrap: false }
}

impl Style {
    pub fn semi(self) -> Self {
        Self { semi: true, ..self }
    }
    pub fn center(self) -> Self {
        Self { align: Align::Center, ..self }
    }
    pub fn right(self) -> Self {
        Self { align: Align::Right, ..self }
    }
    pub fn wrap(self) -> Self {
        Self { wrap: true, ..self }
    }
}

type FormatKey = (u32, bool, Align, bool);

pub struct Gfx {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    rt: Option<(ID2D1HwndRenderTarget, ID2D1SolidColorBrush)>,
    formats: RefCell<HashMap<FormatKey, IDWriteTextFormat>>,
    round: ID2D1StrokeStyle,
    display: HSTRING,
    pub text_font: HSTRING,
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts = None;
            write.GetSystemFontCollection(&mut fonts, false)?;
            let pick = |name: &str| {
                let (mut i, mut found) = (0, Default::default());
                if let Some(f) = &fonts {
                    let _ = f.FindFamilyName(&HSTRING::from(name), &mut i, &mut found);
                }
                HSTRING::from(if found.as_bool() { name } else { "Segoe UI" })
            };
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    ..Default::default()
                },
                None,
            )?;
            Ok(Self {
                display: pick("Segoe UI Variable Display"),
                text_font: pick("Segoe UI Variable Text"),
                factory,
                write,
                rt: None,
                formats: RefCell::default(),
                round,
            })
        }
    }

    pub fn begin(&mut self, hwnd: HWND, w: u32, h: u32, dpi: f32) -> Result<()> {
        if self.rt.is_none() {
            let common = D2D1_RENDER_TARGET_PROPERTIES { dpiX: dpi, dpiY: dpi, ..Default::default() };
            let own = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U { width: w, height: h },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            unsafe {
                let rt = self.factory.CreateHwndRenderTarget(&common, &own)?;
                let brush = rt.CreateSolidColorBrush(&Color::default(), None)?;
                self.rt = Some((rt, brush));
            }
        }
        let rt = self.rt();
        unsafe {
            rt.SetDpi(dpi, dpi);
            let now = rt.GetPixelSize();
            if (now.width, now.height) != (w, h) {
                rt.Resize(&D2D_SIZE_U { width: w, height: h })?;
            }
            rt.BeginDraw();
        }
        Ok(())
    }

    /// `false` - устройство пропало, кадр надо повторить.
    pub fn end(&mut self) -> bool {
        let ok = unsafe { self.rt().EndDraw(None, None) }.is_ok();
        if !ok {
            self.rt = None;
        }
        ok
    }

    fn rt(&self) -> &ID2D1HwndRenderTarget {
        &self.rt.as_ref().expect("рисуем только между begin и end").0
    }

    fn brush(&self, c: Color) -> &ID2D1SolidColorBrush {
        let b = &self.rt.as_ref().expect("рисуем только между begin и end").1;
        unsafe { b.SetColor(&c) };
        b
    }

    pub fn clear(&self, c: Color) {
        unsafe { self.rt().Clear(Some(&c)) };
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        unsafe {
            if radius > 0.0 {
                self.rt().FillRoundedRectangle(&r.rounded(radius), self.brush(c));
            } else {
                self.rt().FillRectangle(&r.d2d(), self.brush(c));
            }
        }
    }

    /// Заливка сверху вниз.
    pub fn shade(&self, r: Rect, radius: f32, top: Color, bottom: Color) {
        let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: top }, D2D1_GRADIENT_STOP { position: 1.0, color: bottom }];
        let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 { X: r.x, Y: r.y },
            endPoint: Vector2 { X: r.x, Y: r.bottom() },
        };
        let brush = || unsafe {
            let stops = self.rt().CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            self.rt().CreateLinearGradientBrush(&ends, None, &stops)
        };
        match brush() {
            Ok(b) => unsafe { self.rt().FillRoundedRectangle(&r.rounded(radius), &b) },
            Err(_) => self.fill(r, radius, top),
        }
    }

    pub fn stroke(&self, r: Rect, radius: f32, c: Color, width: f32) {
        // линия целиком внутри прямоугольника
        let r = r.grow(-width / 2.0);
        unsafe { self.rt().DrawRoundedRectangle(&r.rounded(radius), self.brush(c), width, None) };
    }

    pub fn dot(&self, (x, y): (f32, f32), r: f32, c: Color) {
        let e = D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: r, radiusY: r };
        unsafe { self.rt().FillEllipse(&e, self.brush(c)) };
    }

    pub fn line(&self, (x0, y0): (f32, f32), (x1, y1): (f32, f32), c: Color, width: f32) {
        let (a, b) = (Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 });
        unsafe { self.rt().DrawLine(a, b, self.brush(c), width, &self.round) };
    }

    pub fn star(&self, (x, y): (f32, f32), r: f32, c: Color) {
        let point = |i: u32| {
            let a = i as f32 * std::f32::consts::PI / 5.0;
            let r = if i.is_multiple_of(2) { r } else { r * 0.48 };
            Vector2 { X: x + r * a.sin(), Y: y - r * a.cos() }
        };
        let draw = || unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(point(0), D2D1_FIGURE_BEGIN_FILLED);
            for i in 1..10 {
                sink.AddLine(point(i));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            self.rt().FillGeometry(&path, self.brush(c), None);
            // обводка тем же цветом скругляет лучи
            self.rt().DrawGeometry(&path, self.brush(c), r * 0.16, &self.round);
            Result::Ok(())
        };
        let _ = draw();
    }

    pub fn clip(&self, r: Rect) {
        unsafe { self.rt().PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) };
    }

    pub fn unclip(&self) {
        unsafe { self.rt().PopAxisAlignedClip() };
    }

    fn format(&self, s: &Style) -> Result<IDWriteTextFormat> {
        let key = ((s.size * 10.0) as u32, s.semi, s.align, s.wrap);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Ok(f.clone());
        }
        let family = if s.size >= 20.0 { &self.display } else { &self.text_font };
        let weight = if s.semi { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        unsafe {
            let f = self.write.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                s.size,
                w!("ru-ru"),
            )?;
            f.SetTextAlignment(match s.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            if !s.wrap {
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let dots = self.write.CreateEllipsisTrimmingSign(&f)?;
                let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                f.SetTrimming(&trim, &dots)?;
            }
            self.formats.borrow_mut().insert(key, f.clone());
            Ok(f)
        }
    }

    pub fn layout(&self, text: &str, s: &Style, w: f32, h: f32) -> Result<IDWriteTextLayout> {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe { self.write.CreateTextLayout(&text, &self.format(s)?, w.max(0.0), h.max(0.0)) }
    }

    pub fn text(&self, text: &str, r: Rect, s: Style) {
        if let Ok(l) = self.layout(text, &s, r.w, r.h) {
            self.draw_layout(&l, r.x, r.y, s.color);
        }
    }

    pub fn draw_layout(&self, l: &IDWriteTextLayout, x: f32, y: f32, c: Color) {
        let at = Vector2 { X: x, Y: y };
        unsafe { self.rt().DrawTextLayout(at, l, self.brush(c), D2D1_DRAW_TEXT_OPTIONS_NONE) };
    }

    /// Красит символы готового текста; кисть живёт вместе с ним.
    pub fn tint(&self, l: &IDWriteTextLayout, start: usize, len: usize, c: Color) {
        let range = DWRITE_TEXT_RANGE { startPosition: start as u32, length: len as u32 };
        unsafe {
            if let Ok(b) = self.rt().CreateSolidColorBrush(&c, None) {
                let _ = l.SetDrawingEffect(&b, range);
            }
        }
    }

    /// Одинаковый шаг строк вместо шага самого шрифта.
    pub fn spacing(l: &IDWriteTextLayout, line: f32) {
        unsafe {
            let _ = l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, line * 0.69);
        }
    }

    /// Где стоит каждый символ: номер строки, отступ и ширина.
    pub fn places(l: &IDWriteTextLayout) -> Vec<(usize, f32, f32)> {
        let (mut clusters, mut lines, mut n, mut m) = (Vec::new(), Vec::new(), 0, 0);
        unsafe {
            let _ = l.GetClusterMetrics(None, &mut n);
            clusters.resize(n as usize, DWRITE_CLUSTER_METRICS::default());
            let _ = l.GetClusterMetrics(Some(&mut clusters), &mut n);
            let _ = l.GetLineMetrics(None, &mut m);
            lines.resize(m as usize, DWRITE_LINE_METRICS::default());
            let _ = l.GetLineMetrics(Some(&mut lines), &mut m);
        }
        let ends: Vec<u32> = lines
            .iter()
            .scan(0, |end, l| {
                *end += l.length;
                Some(*end)
            })
            .collect();
        let (mut out, mut row, mut x) = (Vec::new(), 0, 0.0);
        for c in clusters {
            if ends.get(row).is_some_and(|&end| out.len() as u32 >= end) {
                (row, x) = (row + 1, 0.0);
            }
            out.extend((0..c.length.max(1)).map(|_| (row, x, c.width)));
            x += c.width;
        }
        out
    }

    /// Ширина и высота текста, уложенного в `width`.
    pub fn measure(&self, text: &str, s: &Style, width: f32) -> (f32, f32) {
        let mut m = DWRITE_TEXT_METRICS::default();
        if let Ok(l) = self.layout(text, &Style { align: Align::Left, ..*s }, width, 1e4) {
            unsafe {
                let _ = l.GetMetrics(&mut m);
            }
        }
        (m.widthIncludingTrailingWhitespace.ceil(), m.height)
    }

    /// Клавиша: боковина и верхняя грань, которая уходит вниз при нажатии. Возвращает грань.
    pub fn cap(&self, r: Rect, press: f32, face: Color, side: Color) -> Rect {
        let lip = (r.h * 0.085).clamp(2.0, 6.0);
        let inset = lip * 0.5;
        let radius = (r.h * 0.15).clamp(4.0, 10.0);
        let sink = press.clamp(0.0, 1.0) * lip * 0.7;
        let black = Color { r: 0.0, g: 0.0, b: 0.0, a: side.a };
        // тень тем короче, чем глубже нажата клавиша
        let shadow = Color { a: 0.13 * side.a, ..black };
        self.fill(rect(r.x + 0.5, r.y + 2.0, r.w - 1.0, r.h - sink * 0.4), radius, shadow);
        let low = mix(side, black, 0.12);
        self.shade(rect(r.x, r.y + sink * 0.6, r.w, r.h - sink * 0.6), radius, side, low);
        let top = rect(r.x + inset, r.y + inset * 0.4 + sink, r.w - inset * 2.0, r.h - lip - inset * 0.4);
        self.shade(top, radius - 1.0, face, mix(face, side, 0.13));
        top
    }
}
