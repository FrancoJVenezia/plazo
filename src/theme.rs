use crate::model::ThemeMode;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
};

#[derive(Debug, Clone, Copy)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn to_argb(self) -> u32 {
        ((self.a as u32) << 24)
            | ((self.r as u32) << 16)
            | ((self.g as u32) << 8)
            | (self.b as u32)
    }

    pub const fn to_colorref(self) -> u32 {
        ((self.b as u32) << 16) | ((self.g as u32) << 8) | (self.r as u32)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub mode: ThemeMode,
    pub bg: Color,
    pub surface: Color,
    pub surface_hover: Color,
    pub input_bg: Color,
    pub border: Color,
    pub border_focus: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_done: Color,
    pub short_accent: Color,
    pub short_pill_bg: Color,
    pub short_pill_text: Color,
    pub medium_accent: Color,
    pub medium_pill_bg: Color,
    pub medium_pill_text: Color,
    pub done_green: Color,
    pub danger: Color,
}

impl Theme {
    pub fn from_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }

    pub const fn dark() -> Self {
        Self {
            mode: ThemeMode::Dark,
            bg: Color::rgb(0x12, 0x14, 0x18),
            surface: Color::rgb(0x1B, 0x1F, 0x27),
            surface_hover: Color::rgb(0x23, 0x28, 0x34),
            input_bg: Color::rgb(0x16, 0x19, 0x20),
            border: Color::rgb(0x2A, 0x30, 0x3C),
            border_focus: Color::rgb(0x47, 0x55, 0x69),
            text: Color::rgb(0xEC, 0xEF, 0xF4),
            text_muted: Color::rgb(0x8B, 0x95, 0xA5),
            text_done: Color::rgb(0x5C, 0x65, 0x74),
            short_accent: Color::rgb(0xF5, 0x9E, 0x0B),
            short_pill_bg: Color::rgb(0x2D, 0x24, 0x14),
            short_pill_text: Color::rgb(0xFB, 0xBF, 0x24),
            medium_accent: Color::rgb(0x38, 0xBD, 0xF8),
            medium_pill_bg: Color::rgb(0x12, 0x26, 0x34),
            medium_pill_text: Color::rgb(0x7D, 0xD3, 0xFC),
            done_green: Color::rgb(0x22, 0xC5, 0x5E),
            danger: Color::rgb(0xEF, 0x44, 0x44),
        }
    }

    pub const fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            bg: Color::rgb(0xF5, 0xF6, 0xF8),
            surface: Color::rgb(0xFF, 0xFF, 0xFF),
            surface_hover: Color::rgb(0xEE, 0xF1, 0xF6),
            input_bg: Color::rgb(0xFF, 0xFF, 0xFF),
            border: Color::rgb(0xDC, 0xE1, 0xE8),
            border_focus: Color::rgb(0x94, 0xA3, 0xB8),
            text: Color::rgb(0x18, 0x1C, 0x24),
            text_muted: Color::rgb(0x5E, 0x68, 0x78),
            text_done: Color::rgb(0x9A, 0xA3, 0xB2),
            short_accent: Color::rgb(0xD9, 0x77, 0x06),
            short_pill_bg: Color::rgb(0xFE, 0xF3, 0xC7),
            short_pill_text: Color::rgb(0xB4, 0x53, 0x09),
            medium_accent: Color::rgb(0x02, 0x84, 0xC7),
            medium_pill_bg: Color::rgb(0xE0, 0xF2, 0xFE),
            medium_pill_text: Color::rgb(0x03, 0x69, 0xA1),
            done_green: Color::rgb(0x16, 0xA3, 0x4A),
            danger: Color::rgb(0xDC, 0x26, 0x26),
        }
    }
}

pub fn detect_system_theme() -> ThemeMode {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let value_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let status = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        );
        if status != 0 || hkey.is_null() {
            return ThemeMode::Dark;
        }

        let mut data: u32 = 0;
        let mut data_size: u32 = std::mem::size_of::<u32>() as u32;
        let mut reg_type: u32 = 0;
        let res = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            (&mut data as *mut u32).cast::<u8>(),
            &mut data_size,
        );
        RegCloseKey(hkey);

        if res == 0 && reg_type == REG_DWORD {
            if data == 1 {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            }
        } else {
            ThemeMode::Dark
        }
    }
}
