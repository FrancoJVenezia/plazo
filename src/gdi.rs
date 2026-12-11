use crate::theme::Color;
use windows_sys::Win32::Foundation::{COLORREF, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, SelectObject, SetBkMode, SetTextColor, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DIB_RGB_COLORS, DT_CALCRECT, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, HBITMAP, HBRUSH, HDC, HFONT, HGDIOBJ,
    OUT_DEFAULT_PRECIS, RGBQUAD, TRANSPARENT,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreatePen1,
    GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen,
    GdipDrawEllipse, GdipDrawLine, GdipDrawPath, GdipFillEllipse, GdipFillPath, GdipSetPenEndCap,
    GdipSetPenStartCap, GdipSetSmoothingMode, GdiplusShutdown, GdiplusStartup,
    GdiplusStartupInput, GpBrush, GpGraphics, GpPath, GpPen, GpSolidFill, LineCapRound,
    SmoothingModeAntiAlias, UnitPixel,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, CreateIconIndirect, HICON, ICONINFO, LR_DEFAULTCOLOR,
};

const EMBEDDED_ICO: &[u8] = include_bytes!("../assets/plazo.ico");

pub struct GdiPlusGuard {
    token: usize,
}

impl GdiPlusGuard {
    pub fn init() -> Self {
        let mut token: usize = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        unsafe {
            GdiplusStartup(&mut token, &input, std::ptr::null_mut());
        }
        Self { token }
    }
}

impl Drop for GdiPlusGuard {
    fn drop(&mut self) {
        if self.token != 0 {
            unsafe {
                GdiplusShutdown(self.token);
            }
        }
    }
}

pub struct UiFont(pub HFONT);

impl Drop for UiFont {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteObject(self.0 as HGDIOBJ);
            }
        }
    }
}

pub struct UiBrush(pub HBRUSH);

impl UiBrush {
    pub fn new(color: Color) -> Self {
        let h = unsafe { CreateSolidBrush(color.to_colorref() as COLORREF) };
        Self(h)
    }
}

impl Drop for UiBrush {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteObject(self.0 as HGDIOBJ);
            }
        }
    }
}

pub struct MemCanvas {
    pub hdc: HDC,
    bmp: HBITMAP,
    old_bmp: HGDIOBJ,
}

impl MemCanvas {
    pub fn new(target_hdc: HDC, width: i32, height: i32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        unsafe {
            let hdc = CreateCompatibleDC(target_hdc);
            let bmp = CreateCompatibleBitmap(target_hdc, w, h);
            let old_bmp = SelectObject(hdc, bmp as HGDIOBJ);
            Self {
                hdc,
                bmp,
                old_bmp,
            }
        }
    }
}

impl Drop for MemCanvas {
    fn drop(&mut self) {
        unsafe {
            if !self.old_bmp.is_null() {
                SelectObject(self.hdc, self.old_bmp);
            }
            if !self.bmp.is_null() {
                DeleteObject(self.bmp as HGDIOBJ);
            }
            if !self.hdc.is_null() {
                DeleteDC(self.hdc);
            }
        }
    }
}

pub fn create_ui_font(height_px: i32, weight: i32, strikeout: bool) -> UiFont {
    let family = if (550..=650).contains(&weight) {
        "Segoe UI Semibold\0"
    } else {
        "Segoe UI\0"
    };
    let face: Vec<u16> = family.encode_utf16().collect();
    let hfont = unsafe {
        CreateFontW(
            -height_px.abs(),
            0,
            0,
            0,
            weight,
            0,
            0,
            if strikeout { 1 } else { 0 },
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            0,
            face.as_ptr(),
        )
    };
    UiFont(hfont)
}

pub fn measure_wrapped_text_height(font: HFONT, text: &str, max_width: i32) -> i32 {
    if text.is_empty() {
        return 20;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: max_width.max(1),
        bottom: 0,
    };
    unsafe {
        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        let old_font = SelectObject(hdc, font as HGDIOBJ);
        DrawTextW(
            hdc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut rect,
            DT_CALCRECT | DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
        );
        SelectObject(hdc, old_font);
        DeleteDC(hdc);
    }
    (rect.bottom - rect.top).max(16)
}

pub fn draw_wrapped_text(
    hdc: HDC,
    font: HFONT,
    text: &str,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    color: Color,
) {
    if right <= left || bottom <= top {
        return;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut rect = RECT {
        left,
        top,
        right,
        bottom,
    };
    unsafe {
        let old_font = SelectObject(hdc, font as HGDIOBJ);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color.to_colorref() as COLORREF);
        DrawTextW(
            hdc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut rect,
            DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
        );
        SelectObject(hdc, old_font);
    }
}

pub fn draw_text(
    hdc: HDC,
    font: HFONT,
    text: &str,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    color: Color,
    extra_flags: u32,
) {
    if right <= left || bottom <= top {
        return;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut rect = RECT {
        left,
        top,
        right,
        bottom,
    };
    unsafe {
        let old_font = SelectObject(hdc, font as HGDIOBJ);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color.to_colorref() as COLORREF);
        DrawTextW(
            hdc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut rect,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX | extra_flags,
        );
        SelectObject(hdc, old_font);
    }
}

pub struct GpCanvas {
    gfx: *mut GpGraphics,
}

impl GpCanvas {
    pub fn from_hdc(hdc: HDC) -> Option<Self> {
        let mut gfx: *mut GpGraphics = std::ptr::null_mut();
        unsafe {
            if GdipCreateFromHDC(hdc, &mut gfx) != 0 || gfx.is_null() {
                return None;
            }
            GdipSetSmoothingMode(gfx, SmoothingModeAntiAlias);
        }
        Some(Self { gfx })
    }

    fn make_rounded_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
        let mut path: *mut GpPath = std::ptr::null_mut();
        let radius = r.min(w * 0.5).min(h * 0.5).max(0.0);
        unsafe {
            if GdipCreatePath(0, &mut path) != 0 || path.is_null() {
                return std::ptr::null_mut();
            }
            if radius <= 0.1 {
                let d = 0.5_f32;
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            } else {
                let d = radius * 2.0;
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            }
            GdipClosePathFigure(path);
        }
        path
    }

    pub fn fill_rounded_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            let path = Self::make_rounded_path(x, y, w, h, r);
            if path.is_null() {
                return;
            }
            let mut brush: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(color.to_argb(), &mut brush) == 0 && !brush.is_null() {
                GdipFillPath(self.gfx, brush as *mut GpBrush, path);
                GdipDeleteBrush(brush as *mut GpBrush);
            }
            GdipDeletePath(path);
        }
    }

    pub fn stroke_rounded_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        color: Color,
        stroke_w: f32,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        unsafe {
            let path = Self::make_rounded_path(x, y, w, h, r);
            if path.is_null() {
                return;
            }
            let mut pen: *mut GpPen = std::ptr::null_mut();
            if GdipCreatePen1(color.to_argb(), stroke_w, UnitPixel, &mut pen) == 0 && !pen.is_null()
            {
                GdipDrawPath(self.gfx, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
    }

    pub fn fill_and_stroke_rounded_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        fill: Color,
        stroke: Color,
        stroke_w: f32,
    ) {
        self.fill_rounded_rect(x, y, w, h, r, fill);
        self.stroke_rounded_rect(x, y, w, h, r, stroke, stroke_w);
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, radius: f32, color: Color) {
        unsafe {
            let mut brush: *mut GpSolidFill = std::ptr::null_mut();
            if GdipCreateSolidFill(color.to_argb(), &mut brush) == 0 && !brush.is_null() {
                GdipFillEllipse(
                    self.gfx,
                    brush as *mut GpBrush,
                    cx - radius,
                    cy - radius,
                    radius * 2.0,
                    radius * 2.0,
                );
                GdipDeleteBrush(brush as *mut GpBrush);
            }
        }
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        unsafe {
            let mut pen: *mut GpPen = std::ptr::null_mut();
            if GdipCreatePen1(color.to_argb(), stroke_w, UnitPixel, &mut pen) == 0 && !pen.is_null()
            {
                GdipDrawEllipse(
                    self.gfx,
                    pen,
                    cx - radius,
                    cy - radius,
                    radius * 2.0,
                    radius * 2.0,
                );
                GdipDeletePen(pen);
            }
        }
    }

    fn draw_round_line(&self, x1: f32, y1: f32, x2: f32, y2: f32, color: Color, stroke_w: f32) {
        unsafe {
            let mut pen: *mut GpPen = std::ptr::null_mut();
            if GdipCreatePen1(color.to_argb(), stroke_w, UnitPixel, &mut pen) == 0 && !pen.is_null()
            {
                GdipSetPenStartCap(pen, LineCapRound);
                GdipSetPenEndCap(pen, LineCapRound);
                GdipDrawLine(self.gfx, pen, x1, y1, x2, y2);
                GdipDeletePen(pen);
            }
        }
    }

    pub fn draw_checkmark(&self, cx: f32, cy: f32, size: f32, color: Color, stroke_w: f32) {
        self.draw_checkmark_progress(cx, cy, size, color, stroke_w, 1.0);
    }

    pub fn draw_checkmark_progress(
        &self,
        cx: f32,
        cy: f32,
        size: f32,
        color: Color,
        stroke_w: f32,
        progress: f32,
    ) {
        let p = progress.clamp(0.0, 1.0);
        if p <= 0.01 {
            return;
        }
        let s = size * 0.5;
        let x0 = cx - s * 0.72;
        let y0 = cy + s * 0.05;
        let x1 = cx - s * 0.16;
        let y1 = cy + s * 0.62;
        let x2 = cx + s * 0.78;
        let y2 = cy - s * 0.52;

        if p <= 0.42 {
            let t = p / 0.42;
            self.draw_round_line(x0, y0, x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, color, stroke_w);
        } else {
            let t = (p - 0.42) / 0.58;
            self.draw_round_line(x0, y0, x1, y1, color, stroke_w);
            self.draw_round_line(x1, y1, x1 + (x2 - x1) * t, y1 + (y2 - y1) * t, color, stroke_w);
        }
    }

    pub fn draw_play_icon(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        let x0 = cx - radius * 0.45;
        let x1 = cx + radius * 0.68;
        let y_top = cy - radius * 0.65;
        let y_bot = cy + radius * 0.65;
        self.draw_round_line(x0, y_top, x1, cy, color, stroke_w);
        self.draw_round_line(x1, cy, x0, y_bot, color, stroke_w);
        self.draw_round_line(x0, y_bot, x0, y_top, color, stroke_w);
    }

    pub fn draw_pause_icon(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        let dx = radius * 0.36;
        let dy = radius * 0.58;
        self.draw_round_line(cx - dx, cy - dy, cx - dx, cy + dy, color, stroke_w);
        self.draw_round_line(cx + dx, cy - dy, cx + dx, cy + dy, color, stroke_w);
    }

    pub fn draw_chevron(&self, cx: f32, cy: f32, radius: f32, expanded: bool, color: Color, stroke_w: f32) {
        if expanded {
            self.draw_round_line(cx - radius * 0.6, cy - radius * 0.25, cx, cy + radius * 0.35, color, stroke_w);
            self.draw_round_line(cx, cy + radius * 0.35, cx + radius * 0.6, cy - radius * 0.25, color, stroke_w);
        } else {
            self.draw_round_line(cx - radius * 0.25, cy - radius * 0.6, cx + radius * 0.35, cy, color, stroke_w);
            self.draw_round_line(cx + radius * 0.35, cy, cx - radius * 0.25, cy + radius * 0.6, color, stroke_w);
        }
    }

    pub fn draw_return_icon(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        let rx = cx + radius * 0.6;
        let lx = cx - radius * 0.55;
        let ty = cy - radius * 0.45;
        let by = cy + radius * 0.32;
        self.draw_round_line(rx, ty, rx, by, color, stroke_w);
        self.draw_round_line(rx, by, lx, by, color, stroke_w);
        self.draw_round_line(lx + radius * 0.35, by - radius * 0.32, lx, by, color, stroke_w);
        self.draw_round_line(lx + radius * 0.35, by + radius * 0.32, lx, by, color, stroke_w);
    }

    pub fn draw_plus_icon(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        self.draw_round_line(cx - radius, cy, cx + radius, cy, color, stroke_w);
        self.draw_round_line(cx, cy - radius, cx, cy + radius, color, stroke_w);
    }

    pub fn draw_close_icon(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        self.draw_round_line(cx - radius, cy - radius, cx + radius, cy + radius, color, stroke_w);
        self.draw_round_line(cx + radius, cy - radius, cx - radius, cy + radius, color, stroke_w);
    }

    pub fn draw_swap_icon(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        let w = radius;
        let y1 = cy - radius * 0.42;
        let y2 = cy + radius * 0.42;
        let arrow = radius * 0.35;
        // Top arrow ->
        self.draw_round_line(cx - w, y1, cx + w, y1, color, stroke_w);
        self.draw_round_line(cx + w - arrow, y1 - arrow, cx + w, y1, color, stroke_w);
        self.draw_round_line(cx + w - arrow, y1 + arrow, cx + w, y1, color, stroke_w);
        // Bottom arrow <-
        self.draw_round_line(cx - w, y2, cx + w, y2, color, stroke_w);
        self.draw_round_line(cx - w + arrow, y2 - arrow, cx - w, y2, color, stroke_w);
        self.draw_round_line(cx - w + arrow, y2 + arrow, cx - w, y2, color, stroke_w);
    }

    #[allow(dead_code)]
    pub fn draw_edit_icon(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        let r = radius * 0.85;
        // Minimal pencil diagonal + tip
        self.draw_round_line(cx - r * 0.7, cy + r * 0.7, cx + r * 0.6, cy - r * 0.6, color, stroke_w);
        self.draw_round_line(cx - r * 0.85, cy + r * 0.85, cx - r * 0.4, cy + r * 0.85, color, stroke_w);
        self.draw_round_line(cx + r * 0.35, cy - r * 0.85, cx + r * 0.85, cy - r * 0.35, color, stroke_w);
    }

    pub fn draw_sun_icon(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        self.stroke_circle(cx, cy, radius * 0.42, color, stroke_w);
        let r_in = radius * 0.66;
        let r_out = radius * 0.92;
        for i in 0..8 {
            let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
            let cos = angle.cos();
            let sin = angle.sin();
            self.draw_round_line(
                cx + cos * r_in,
                cy + sin * r_in,
                cx + cos * r_out,
                cy + sin * r_out,
                color,
                stroke_w,
            );
        }
    }

    pub fn draw_moon_icon(&self, cx: f32, cy: f32, radius: f32, color: Color, stroke_w: f32) {
        // Clean crescent moon using two arcs/strokes
        let r = radius * 0.65;
        unsafe {
            let mut path: *mut GpPath = std::ptr::null_mut();
            if GdipCreatePath(0, &mut path) == 0 && !path.is_null() {
                GdipAddPathArc(path, cx - r, cy - r, r * 2.0, r * 2.0, 50.0, 240.0);
                let mut pen: *mut GpPen = std::ptr::null_mut();
                if GdipCreatePen1(color.to_argb(), stroke_w, UnitPixel, &mut pen) == 0
                    && !pen.is_null()
                {
                    GdipSetPenStartCap(pen, LineCapRound);
                    GdipSetPenEndCap(pen, LineCapRound);
                    GdipDrawPath(self.gfx, pen, path);
                    GdipDeletePen(pen);
                }
                GdipDeletePath(path);
            }
        }
        self.draw_round_line(
            cx + r * 0.42,
            cy - r * 0.88,
            cx + r * 0.15,
            cy - r * 0.12,
            color,
            stroke_w,
        );
        self.draw_round_line(
            cx + r * 0.15,
            cy - r * 0.12,
            cx + r * 0.65,
            cy + r * 0.62,
            color,
            stroke_w,
        );
    }
}

impl Drop for GpCanvas {
    fn drop(&mut self) {
        if !self.gfx.is_null() {
            unsafe {
                GdipDeleteGraphics(self.gfx);
            }
        }
    }
}

fn load_embedded_icon(size: i32) -> HICON {
    if EMBEDDED_ICO.len() < 6 {
        return std::ptr::null_mut();
    }
    let count = u16::from_le_bytes([EMBEDDED_ICO[4], EMBEDDED_ICO[5]]) as usize;
    if EMBEDDED_ICO.len() < 6 + count * 16 {
        return std::ptr::null_mut();
    }
    let target_byte = if size >= 256 { 0u8 } else { size as u8 };

    let mut chosen: Option<(usize, usize)> = None;
    for i in 0..count {
        let base = 6 + i * 16;
        let w = EMBEDDED_ICO[base];
        let bytes_in_res = u32::from_le_bytes([
            EMBEDDED_ICO[base + 8],
            EMBEDDED_ICO[base + 9],
            EMBEDDED_ICO[base + 10],
            EMBEDDED_ICO[base + 11],
        ]) as usize;
        let offset = u32::from_le_bytes([
            EMBEDDED_ICO[base + 12],
            EMBEDDED_ICO[base + 13],
            EMBEDDED_ICO[base + 14],
            EMBEDDED_ICO[base + 15],
        ]) as usize;

        if offset.saturating_add(bytes_in_res) <= EMBEDDED_ICO.len() && w == target_byte {
            chosen = Some((offset, bytes_in_res));
            break;
        }
    }

    let Some((offset, len)) = chosen else {
        return std::ptr::null_mut();
    };
    let slice = &EMBEDDED_ICO[offset..offset + len];
    unsafe {
        CreateIconFromResourceEx(
            slice.as_ptr(),
            slice.len() as u32,
            1,
            0x00030000,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    }
}

pub fn create_app_icon(size: i32) -> HICON {
    let embedded = load_embedded_icon(size);
    if !embedded.is_null() {
        return embedded;
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [RGBQUAD {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbReserved: 0,
        }],
    };

    unsafe {
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        let color_bmp = CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let mask_bmp = CreateCompatibleBitmap(hdc, size, size);

        if color_bmp.is_null() || mask_bmp.is_null() {
            if !color_bmp.is_null() {
                DeleteObject(color_bmp as HGDIOBJ);
            }
            if !mask_bmp.is_null() {
                DeleteObject(mask_bmp as HGDIOBJ);
            }
            DeleteDC(hdc);
            return std::ptr::null_mut();
        }

        let old_bmp = SelectObject(hdc, color_bmp as HGDIOBJ);
        if !bits.is_null() {
            std::ptr::write_bytes(bits, 0, (size * size * 4) as usize);
        }

        if let Some(gp) = GpCanvas::from_hdc(hdc) {
            let s = size as f32;
            let pad = s * 0.08;
            let box_size = s - pad * 2.0;
            let radius = s * 0.24;
            gp.fill_rounded_rect(
                pad,
                pad,
                box_size,
                box_size,
                radius,
                Color::rgb(0x1B, 0x1F, 0x27),
            );
            gp.stroke_rounded_rect(
                pad,
                pad,
                box_size,
                box_size,
                radius,
                Color::rgb(0xF5, 0x9E, 0x0B),
                (s * 0.07).max(1.5),
            );
            gp.draw_checkmark(
                s * 0.5,
                s * 0.52,
                s * 0.44,
                Color::rgb(0x38, 0xBD, 0xF8),
                (s * 0.11).max(2.0),
            );
        }

        SelectObject(hdc, old_bmp);

        let icon_info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let hicon = CreateIconIndirect(&icon_info);

        DeleteObject(color_bmp as HGDIOBJ);
        DeleteObject(mask_bmp as HGDIOBJ);
        DeleteDC(hdc);
        hicon
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

    #[test]
    fn embedded_icon_loads_32_and_16() {
        let h32 = create_app_icon(32);
        assert!(!h32.is_null());
        let h16 = create_app_icon(16);
        assert!(!h16.is_null());
        unsafe {
            DestroyIcon(h32);
            DestroyIcon(h16);
        }
    }
}
