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

    #[allow(dead_code)]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self {
            r: self.r,
            g: self.g,
            b: self.b,
            a,
        }
    }

    pub fn lerp(self, other: Color, t: f32) -> Self {
        let c = t.clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| -> u8 {
            ((a as f32) + ((b as f32) - (a as f32)) * c).round().clamp(0.0, 255.0) as u8
        };
        Self {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
            a: mix(self.a, other.a),
        }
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
    pub doing_bg: Color,
    pub doing_accent: Color,
    pub doing_pill_bg: Color,
    pub doing_pill_text: Color,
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
            bg: Color::rgb(0x0F, 0x11, 0x17),
            surface: Color::rgb(0x16, 0x1A, 0x23),
            surface_hover: Color::rgb(0x1C, 0x22, 0x2E),
            input_bg: Color::rgb(0x17, 0x1B, 0x24),
            border: Color::rgb(0x26, 0x2C, 0x3A),
            border_focus: Color::rgb(0x4B, 0x55, 0x6B),
            text: Color::rgb(0xED, 0xF0, 0xF7),
            text_muted: Color::rgb(0x88, 0x92, 0xA6),
            text_done: Color::rgb(0x52, 0x5B, 0x6E),
            doing_bg: Color::rgb(0x17, 0x1B, 0x2A),
            doing_accent: Color::rgb(0x81, 0x8C, 0xF8),
            doing_pill_bg: Color::rgb(0x21, 0x25, 0x3F),
            doing_pill_text: Color::rgb(0xA5, 0xB4, 0xFC),
            short_accent: Color::rgb(0xF5, 0x9E, 0x0B),
            short_pill_bg: Color::rgb(0x2A, 0x22, 0x13),
            short_pill_text: Color::rgb(0xFB, 0xBF, 0x24),
            medium_accent: Color::rgb(0x38, 0xBD, 0xF8),
            medium_pill_bg: Color::rgb(0x11, 0x24, 0x33),
            medium_pill_text: Color::rgb(0x7D, 0xD3, 0xFC),
            done_green: Color::rgb(0x22, 0xC5, 0x5E),
            danger: Color::rgb(0xF4, 0x3F, 0x5E),
        }
    }

    pub const fn light() -> Self {
        Self {
            mode: ThemeMode::Light,
            bg: Color::rgb(0xF7, 0xF8, 0xFA),
            surface: Color::rgb(0xFF, 0xFF, 0xFF),
            surface_hover: Color::rgb(0xEF, 0xF2, 0xF7),
            input_bg: Color::rgb(0xFF, 0xFF, 0xFF),
            border: Color::rgb(0xE1, 0xE5, 0xED),
            border_focus: Color::rgb(0x94, 0xA3, 0xB8),
            text: Color::rgb(0x16, 0x1A, 0x23),
            text_muted: Color::rgb(0x64, 0x6E, 0x82),
            text_done: Color::rgb(0x9C, 0xA5, 0xB5),
            doing_bg: Color::rgb(0xF3, 0xF4, 0xFF),
            doing_accent: Color::rgb(0x63, 0x66, 0xF1),
            doing_pill_bg: Color::rgb(0xE0, 0xE7, 0xFF),
            doing_pill_text: Color::rgb(0x43, 0x38, 0xCA),
            short_accent: Color::rgb(0xD9, 0x77, 0x06),
            short_pill_bg: Color::rgb(0xFE, 0xF3, 0xC7),
            short_pill_text: Color::rgb(0xB4, 0x53, 0x09),
            medium_accent: Color::rgb(0x02, 0x84, 0xC7),
            medium_pill_bg: Color::rgb(0xE0, 0xF2, 0xFE),
            medium_pill_text: Color::rgb(0x03, 0x69, 0xA1),
            done_green: Color::rgb(0x16, 0xA3, 0x4A),
            danger: Color::rgb(0xE1, 0x1D, 0x48),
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
