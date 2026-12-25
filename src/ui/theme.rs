//! Цвета. Материал - сама клавиатура: графитовый корпус, светлые клавиши,
//! чёрная латиница и красная кириллица.

use windows::Win32::Foundation::{COLORREF, ERROR_SUCCESS};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F as Color;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

pub const fn hex(v: u32) -> Color {
    const fn part(v: u32) -> f32 {
        (v & 0xFF) as f32 / 255.0
    }
    Color { r: part(v >> 16), g: part(v >> 8), b: part(v), a: 1.0 }
}

pub fn alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let f = |a: f32, b: f32| a + (b - a) * t;
    Color { r: f(a.r, b.r), g: f(a.g, b.g), b: f(a.b, b.b), a: f(a.a, b.a) }
}

pub fn colorref(c: Color) -> COLORREF {
    let f = |v: f32| (v * 255.0).round() as u32;
    COLORREF(f(c.r) | f(c.g) << 8 | f(c.b) << 16)
}

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub side: Color,
    pub page: Color,
    /// Карточка с настройками.
    pub card: Color,
    pub ink: Color,
    pub muted: Color,
    pub line: Color,
    /// Корпус клавиатуры и пустое место в нём.
    pub slab: Color,
    pub slot: Color,
    /// Клавиша: верх, боковина, латиница, кириллица.
    pub key: Color,
    pub key_side: Color,
    pub latin: Color,
    pub cyrillic: Color,
    /// Тёмная клавиша главного действия.
    pub main: Color,
    pub main_side: Color,
    pub on_main: Color,
    pub led: Color,
    pub error: Color,
    /// Пальцы от мизинца к указательному.
    pub fingers: [Color; 4],
    pub on_finger: Color,
}

const LIGHT: Theme = Theme {
    dark: false,
    side: hex(0xDDE1E4),
    page: hex(0xF0F2F4),
    card: hex(0xFCFDFD),
    ink: hex(0x1B2126),
    muted: hex(0x57626B),
    line: hex(0xC3CACF),
    slab: hex(0x30373D),
    slot: hex(0x262C31),
    key: hex(0xFBFCFC),
    key_side: hex(0xB4BCC2),
    latin: hex(0x1B2126),
    cyrillic: hex(0xC8281F),
    main: hex(0x39424A),
    main_side: hex(0x1E2429),
    on_main: hex(0xFFFFFF),
    led: hex(0x35B56A),
    error: hex(0xC8281F),
    fingers: [hex(0xA43C72), hex(0x96600F), hex(0x277A50), hex(0x2866A8)],
    on_finger: hex(0xFFFFFF),
};

const DARK: Theme = Theme {
    dark: true,
    side: hex(0x181B1D),
    page: hex(0x1F2326),
    card: hex(0x292E33),
    ink: hex(0xE9ECEE),
    muted: hex(0xA0AAB2),
    line: hex(0x434B52),
    slab: hex(0x15181A),
    slot: hex(0x0E1011),
    key: hex(0x414A52),
    key_side: hex(0x2C3339),
    latin: hex(0xF0F2F3),
    cyrillic: hex(0xFF8A7E),
    main: hex(0xE4E8EA),
    main_side: hex(0x98A2A9),
    on_main: hex(0x1B2126),
    led: hex(0x4FD488),
    error: hex(0xFF8A7E),
    fingers: [hex(0xE58ABA), hex(0xE3B15C), hex(0x74CC9B), hex(0x7FB5EE)],
    on_finger: hex(0x15181A),
};

impl Theme {
    /// Тема приложений из настроек Windows.
    pub fn system() -> Self {
        let (mut light, mut size) = (1u32, 4u32);
        let ok = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut light).cast()),
                Some(&mut size),
            )
        };
        if ok == ERROR_SUCCESS && light == 0 { DARK } else { LIGHT }
    }

    pub fn finger(&self, f: u8) -> Color {
        match f {
            0..=3 => self.fingers[f as usize],
            5..=8 => self.fingers[8 - f as usize],
            _ => self.muted,
        }
    }
}
