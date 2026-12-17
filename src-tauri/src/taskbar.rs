//! Windows 任务栏集成：
//! 1. 缩略图按钮：上一首 / 播放暂停 / 下一首。通过 `ITaskbarList3::ThumbBarAddButtons`
//!    添加按钮，并子类化窗口过程接收 `WM_COMMAND`（`THBN_CLICKED`）。图标在运行时用 GDI
//!    生成 16×16 ARGB 位图：优先用系统图标字体 `Segoe Fluent Icons` / `Segoe MDL2 Assets`
//!    渲染白色字形；两种字体都不可用时回退为自绘字形（白色 + 深色描边）。
//! 2. 自定义任务栏缩略图与悬停实时预览：有当前曲目时用 DWM iconic representation 显示
//!    专辑封面——封面按自身宽高比等比缩放、完整显示不裁切，并贴满一个方向（相对更宽时左右
//!    贴边、上下透明，相对更高时上下贴边、左右透明）；无封面/损坏时在透明底上居中显示
//!    应用图标占位；位图内不画文字。歌曲信息交给系统绘制的文本层（任务栏工具提示与
//!    主/迷你窗窗口标题显示「标题 — 艺术家 — Localplayer」，无曲目为「Localplayer」）；
//!    无当前曲目时关闭 iconic 属性回退默认窗口预览。

use std::sync::Arc;

use crate::player::PlayerEngine;

pub fn register(hwnd: isize, engine: Arc<PlayerEngine>) {
    #[cfg(target_os = "windows")]
    imp::register(hwnd, engine);
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (hwnd, engine);
    }
}

/// 播放状态变化时刷新所有已注册窗口的播放/暂停图标（内部做去重，可每 tick 调用）。
pub fn sync_playing(playing: bool) {
    #[cfg(target_os = "windows")]
    imp::sync_playing(playing);
    #[cfg(not(target_os = "windows"))]
    {
        let _ = playing;
    }
}

/// 当前曲目变化时刷新任务栏缩略图、实时预览与工具提示（内部做去重，可每 tick 调用）。
pub fn sync_track(current: Option<crate::player::QueueTrack>) {
    #[cfg(target_os = "windows")]
    {
        let _ = imp::sync_track(current);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = current;
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::path::Path;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Dwm::{
        DwmInvalidateIconicBitmaps, DwmSetIconicLivePreviewBitmap, DwmSetIconicThumbnail,
        DwmSetWindowAttribute, DWMWA_FORCE_ICONIC_REPRESENTATION, DWMWA_HAS_ICONIC_BITMAP,
    };
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
        DrawTextW, GetGlyphIndicesW, GetTextFaceW, SelectObject, SetBkMode, SetTextColor,
        ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS,
        DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER, DT_NOCLIP, DT_SINGLELINE,
        DT_VCENTER, FF_DONTCARE, FW_NORMAL, GGI_MARK_NONEXISTING_GLYPHS, HBITMAP, HFONT, HGDIOBJ,
        OUT_TT_PRECIS, TRANSPARENT,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, TaskbarList,
        THBF_ENABLED, THBN_CLICKED, THB_FLAGS, THB_ICON, THB_TOOLTIP, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, DestroyIcon, GetClientRect, RegisterWindowMessageW, SetWindowTextW,
        HICON, ICONINFO, WM_COMMAND, WM_DWMSENDICONICLIVEPREVIEWBITMAP, WM_DWMSENDICONICTHUMBNAIL,
        WM_NCDESTROY, WM_SHOWWINDOW,
    };

    use crate::player::{PlayerEngine, QueueTrack};

    const BTN_PREV: u32 = 1001;
    const BTN_PLAY: u32 = 1002;
    const BTN_NEXT: u32 = 1003;
    const SUBCLASS_ID: usize = 0x4C50;

    const ICON_SIZE: i32 = 16;
    const SCRATCH: i32 = 24;
    const ICON_BYTES: usize = (ICON_SIZE * ICON_SIZE * 4) as usize;

    // Segoe Fluent Icons 为 Win11 优先，Segoe MDL2 Assets 为 Win10/11 回退
    const ICON_FONT_CANDIDATES: [&str; 2] = ["Segoe Fluent Icons", "Segoe MDL2 Assets"];
    // 官方媒体字形码位（Private Use Area）：上一首 / 播放 / 暂停 / 下一首
    const GLYPH_PREV: u16 = 0xE892;
    const GLYPH_PLAY: u16 = 0xE768;
    const GLYPH_PAUSE: u16 = 0xE769;
    const GLYPH_NEXT: u16 = 0xE893;

    struct Entry {
        hwnd: isize,
        added: bool,
    }

    struct SubclassData {
        engine: Arc<PlayerEngine>,
    }

    static WINDOWS: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
    static LAST_PLAYING: AtomicU8 = AtomicU8::new(0); // 0 未知, 1 暂停, 2 播放中
    static ICONS: OnceLock<Option<IconSet>> = OnceLock::new();
    static TASKBAR_CREATED_MSG: OnceLock<u32> = OnceLock::new();

    struct IconSet {
        prev: isize,
        play: isize,
        pause: isize,
        next: isize,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Glyph {
        Prev,
        Play,
        Pause,
        Next,
    }

    impl Glyph {
        fn codepoint(self) -> u16 {
            match self {
                Glyph::Prev => GLYPH_PREV,
                Glyph::Play => GLYPH_PLAY,
                Glyph::Pause => GLYPH_PAUSE,
                Glyph::Next => GLYPH_NEXT,
            }
        }
    }

    const ALL_GLYPHS: [Glyph; 4] = [Glyph::Prev, Glyph::Play, Glyph::Pause, Glyph::Next];

    fn wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // ---------- 图标生成（系统图标字体优先，自绘字形回退） ----------

    fn fill_rect(m: &mut [[bool; 16]; 16], x0: i32, x1: i32, y0: i32, y1: i32) {
        for y in y0..y1 {
            for x in x0..x1 {
                if (0..16).contains(&x) && (0..16).contains(&y) {
                    m[y as usize][x as usize] = true;
                }
            }
        }
    }

    /// 以 y=8 为垂直中心，半高从 `half_at(x)` 展开成三角形
    fn fill_triangle(m: &mut [[bool; 16]; 16], x0: i32, x1: i32, half_at: impl Fn(i32) -> f32) {
        for x in x0..=x1 {
            let half = half_at(x);
            let y0 = (8.0 - half).round() as i32;
            let y1 = (8.0 + half).round() as i32;
            fill_rect(m, x, x + 1, y0, y1);
        }
    }

    /// 16×16 字形像素：返回 true 表示白色字形本体。
    fn glyph_pixels(glyph: Glyph) -> [[bool; 16]; 16] {
        let mut m = [[false; 16]; 16];
        match glyph {
            Glyph::Prev => {
                // |◀ ：左侧竖条 + 指向左的三角形
                fill_rect(&mut m, 2, 4, 2, 14);
                fill_triangle(&mut m, 5, 13, |x| 0.75 + (13 - x) as f32 / 8.0 * 5.25);
            }
            Glyph::Play => {
                // ▶ ：指向右的三角形
                fill_triangle(&mut m, 4, 13, |x| 0.75 + (x - 4) as f32 / 9.0 * 5.25);
            }
            Glyph::Pause => {
                // || ：两根 4px 竖条，间距 4px
                fill_rect(&mut m, 2, 6, 2, 14);
                fill_rect(&mut m, 10, 14, 2, 14);
            }
            Glyph::Next => {
                // ▶| ：指向右的三角形 + 右侧竖条
                fill_triangle(&mut m, 2, 10, |x| 0.75 + (10 - x) as f32 / 8.0 * 5.25);
                fill_rect(&mut m, 12, 14, 2, 14);
            }
        }
        m
    }

    /// 自绘回退：16×16 BGRA（白色字形 alpha=255；外圈 1px 深色描边 alpha=200；其余透明）。
    /// 描边为纯黑，直通 alpha 与预乘 alpha 结果一致。
    fn fallback_bgra(glyph: Glyph) -> [u8; ICON_BYTES] {
        let m = glyph_pixels(glyph);
        let mut out = [0u8; ICON_BYTES];
        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let (b, g, r, a) = if m[y as usize][x as usize] {
                    (255, 255, 255, 255)
                } else {
                    let mut near = false;
                    'outer: for dy in -1..=1 {
                        for dx in -1..=1 {
                            let (nx, ny) = (x + dx, y + dy);
                            if (0..ICON_SIZE).contains(&nx)
                                && (0..ICON_SIZE).contains(&ny)
                                && m[ny as usize][nx as usize]
                            {
                                near = true;
                                break 'outer;
                            }
                        }
                    }
                    if near {
                        (0, 0, 0, 200)
                    } else {
                        (0, 0, 0, 0)
                    }
                };
                let i = ((y as usize) * 16 + x as usize) * 4;
                out[i] = b;
                out[i + 1] = g;
                out[i + 2] = r;
                out[i + 3] = a;
            }
        }
        out
    }

    unsafe fn make_font(face_z: &[u16], height: i32, weight: i32) -> HFONT {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            (DEFAULT_PITCH.0 as u32) | (FF_DONTCARE.0 as u32),
            PCWSTR(face_z.as_ptr()),
        )
    }

    /// 判定候选字体真正可用：CreateFont 选入 DC 后读回实际字体名，避免缺字体时被系统替换，
    /// 再用 GetGlyphIndicesW 确认四个媒体字形码位都存在。
    unsafe fn face_has_media_glyphs(face: &str) -> bool {
        let face_z = wide_z(face);
        let hfont = make_font(&face_z, -16, FW_NORMAL.0 as i32);
        if hfont.0.is_null() {
            return false;
        }
        let hdc = CreateCompatibleDC(None);
        if hdc.0.is_null() {
            let _ = DeleteObject(HGDIOBJ(hfont.0));
            return false;
        }
        let old = SelectObject(hdc, HGDIOBJ(hfont.0));
        let actual = {
            let mut buf = [0u16; 64];
            let n = GetTextFaceW(hdc, Some(&mut buf));
            if n <= 0 {
                None
            } else {
                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                Some(String::from_utf16_lossy(&buf[..end]))
            }
        };
        let glyphs = [GLYPH_PREV, GLYPH_PLAY, GLYPH_PAUSE, GLYPH_NEXT];
        let mut indices = [0u16; 4];
        let ret = GetGlyphIndicesW(
            hdc,
            PCWSTR(glyphs.as_ptr()),
            glyphs.len() as i32,
            indices.as_mut_ptr(),
            GGI_MARK_NONEXISTING_GLYPHS,
        );
        let glyphs_ok = ret != 0 && ret != u32::MAX && indices.iter().all(|&g| g != 0xFFFF);
        SelectObject(hdc, old);
        let _ = DeleteObject(HGDIOBJ(hfont.0));
        let _ = DeleteDC(hdc);
        glyphs_ok
            && actual
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case(face))
    }

    /// 把单个字形画到 24×24 临时画布并按墨迹包围盒居中裁进 16×16；
    /// 16px 字号放不下时返回 None（调用方换更小字号重试）。
    unsafe fn draw_centered_glyph(hfont: HFONT, cp: u16) -> Option<[u8; ICON_BYTES]> {
        let n = SCRATCH as usize;
        let hdc = CreateCompatibleDC(None);
        if hdc.0.is_null() {
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SCRATCH,
                biHeight: -SCRATCH, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = ptr::null_mut();
        let Ok(hbm) = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(hdc);
            return None;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(hbm.0));
            let _ = DeleteDC(hdc);
            return None;
        }
        let old_bmp = SelectObject(hdc, HGDIOBJ(hbm.0));
        let old_font = SelectObject(hdc, HGDIOBJ(hfont.0));
        ptr::write_bytes(bits as *mut u8, 0, n * n * 4);
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(0x00FF_FFFF));
        let mut text = [cp];
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: SCRATCH,
            bottom: SCRATCH,
        };
        let drawn = DrawTextW(
            hdc,
            &mut text,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
        );

        let mut raw = [0u8; (SCRATCH * SCRATCH * 4) as usize];
        if drawn > 0 {
            ptr::copy_nonoverlapping(bits as *const u8, raw.as_mut_ptr(), raw.len());
        }
        SelectObject(hdc, old_font);
        SelectObject(hdc, old_bmp);
        let _ = DeleteObject(HGDIOBJ(hbm.0));
        let _ = DeleteDC(hdc);
        if drawn <= 0 {
            return None;
        }

        // 白色字形画在黑色透明底上：RGB 亮度即覆盖率（GDI 不写 alpha 通道）
        let intensity = |x: usize, y: usize| -> u8 {
            let i = (y * n + x) * 4;
            raw[i].max(raw[i + 1]).max(raw[i + 2])
        };
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (n, n, 0usize, 0usize);
        let mut any = false;
        for y in 0..n {
            for x in 0..n {
                if intensity(x, y) >= 12 {
                    any = true;
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        if !any {
            return None;
        }
        let w = max_x - min_x + 1;
        let h = max_y - min_y + 1;
        if w > 16 || h > 16 {
            return None;
        }
        let off_x = (16 - w) / 2;
        let off_y = (16 - h) / 2;
        let mut out = [0u8; ICON_BYTES];
        for y in 0..h {
            for x in 0..w {
                let a = intensity(min_x + x, min_y + y);
                let i = ((off_y + y) * 16 + (off_x + x)) * 4;
                out[i] = 255;
                out[i + 1] = 255;
                out[i + 2] = 255;
                out[i + 3] = a;
            }
        }
        Some(out)
    }

    /// 用指定系统图标字体渲染一个字形（16px 起，放不下时逐级缩小字号）。
    unsafe fn render_system_icon(glyph: Glyph, face: &str) -> Option<[u8; ICON_BYTES]> {
        let face_z = wide_z(face);
        for height in [-16i32, -15, -14, -13, -12] {
            let hfont = make_font(&face_z, height, FW_NORMAL.0 as i32);
            if hfont.0.is_null() {
                return None;
            }
            let out = draw_centered_glyph(hfont, glyph.codepoint());
            let _ = DeleteObject(HGDIOBJ(hfont.0));
            if out.is_some() {
                return out;
            }
        }
        None
    }

    unsafe fn icon_from_bgra(pixels: &[u8; ICON_BYTES]) -> Option<HICON> {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ICON_SIZE,
                biHeight: -ICON_SIZE, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = ptr::null_mut();
        let hbm_color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(hbm_color.0));
            return None;
        }
        ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());

        let zero_mask = [0u16; 16];
        let hbm_mask = CreateBitmap(16, 16, 1, 1, Some(zero_mask.as_ptr() as *const c_void));
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(HGDIOBJ(hbm_color.0));
        let _ = DeleteObject(HGDIOBJ(hbm_mask.0));
        icon.ok()
    }

    /// 依次尝试 Segoe Fluent Icons → Segoe MDL2 Assets；任一字体被判可用后渲染全部四个图标。
    unsafe fn system_font_icons() -> Option<IconSet> {
        for face in ICON_FONT_CANDIDATES {
            if !face_has_media_glyphs(face) {
                continue;
            }
            let mut made: Vec<HICON> = Vec::with_capacity(4);
            let mut ok = true;
            for glyph in ALL_GLYPHS {
                let Some(pixels) = render_system_icon(glyph, face) else {
                    ok = false;
                    break;
                };
                let Some(icon) = icon_from_bgra(&pixels) else {
                    ok = false;
                    break;
                };
                made.push(icon);
            }
            if ok && made.len() == 4 {
                return Some(IconSet {
                    prev: made[0].0 as isize,
                    play: made[1].0 as isize,
                    pause: made[2].0 as isize,
                    next: made[3].0 as isize,
                });
            }
            for h in made {
                let _ = DestroyIcon(h);
            }
            eprintln!("任务栏缩略图按钮：字体 {face} 渲染失败，尝试下一候选");
        }
        None
    }

    unsafe fn fallback_icons() -> Option<IconSet> {
        let prev = icon_from_bgra(&fallback_bgra(Glyph::Prev))?;
        let play = icon_from_bgra(&fallback_bgra(Glyph::Play))?;
        let pause = icon_from_bgra(&fallback_bgra(Glyph::Pause))?;
        let next = icon_from_bgra(&fallback_bgra(Glyph::Next))?;
        Some(IconSet {
            prev: prev.0 as isize,
            play: play.0 as isize,
            pause: pause.0 as isize,
            next: next.0 as isize,
        })
    }

    fn icons() -> Option<&'static IconSet> {
        ICONS
            .get_or_init(|| unsafe {
                if let Some(set) = system_font_icons() {
                    return Some(set);
                }
                eprintln!(
                    "任务栏缩略图按钮：未找到可用的 Segoe Fluent Icons / Segoe MDL2 Assets，回退为自绘字形"
                );
                fallback_icons()
            })
            .as_ref()
    }

    // ---------- 自定义任务栏缩略图：封面等比缩放贴边 / 占位图标透明底居中 ----------

    const PLACEHOLDER_ICON_PNG: &[u8] = include_bytes!("../icons/icon.png");
    const LIVE_PREVIEW_MAX_SIDE: i32 = 1920;
    /// 占位图标的圆角方形边长 = 宽高较小值 × (1 − 2×5%)；有封面时不用此布局
    const ARTWORK_MARGIN_PERCENT: i32 = 5;
    const ARTWORK_RADIUS_PERCENT: i32 = 8;
    const ARTWORK_RADIUS_MAX: i32 = 18;

    static PLACEHOLDER: OnceLock<Option<Arc<Rgba>>> = OnceLock::new();
    static COVER_CACHE: Mutex<Option<(String, Option<Arc<Rgba>>)>> = Mutex::new(None);
    static LAST_TRACK: Mutex<Option<NowPlaying>> = Mutex::new(None);
    static DWM_WARNED: AtomicBool = AtomicBool::new(false);

    /// 缩略图关心的当前曲目字段（用于去重与工具提示）
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct NowPlaying {
        id: i64,
        title: String,
        artist: String,
        cover: Option<String>,
    }

    impl NowPlaying {
        fn from_track(t: &QueueTrack) -> Self {
            Self {
                id: t.id,
                title: t.title.clone(),
                artist: t.artist.clone(),
                cover: t.cover.clone(),
            }
        }
    }

    /// 按 UTF-16 码元截断（不拆代理对），超长时末位放省略号
    fn clip_utf16(s: &str, max_units: usize) -> String {
        if s.encode_utf16().count() <= max_units {
            return s.to_string();
        }
        let budget = max_units.saturating_sub(1);
        let mut out = String::new();
        let mut units = 0;
        for ch in s.chars() {
            let w = ch.len_utf16();
            if units + w > budget {
                break;
            }
            out.push(ch);
            units += w;
        }
        out.push('…');
        out
    }

    /// 系统绘制文本层的歌曲信息：「标题 — 艺术家 — Localplayer」，缺省段省略，无曲目/全空为 Localplayer
    fn title_text(np: Option<&NowPlaying>) -> String {
        const SUFFIX: &str = " — Localplayer";
        let Some(np) = np else {
            return "Localplayer".to_string();
        };
        let (title, artist) = (np.title.trim(), np.artist.trim());
        let head = match (title.is_empty(), artist.is_empty()) {
            (false, false) => format!("{title} — {artist}"),
            (false, true) => title.to_string(),
            (true, false) => artist.to_string(),
            (true, true) => return "Localplayer".to_string(),
        };
        format!("{head}{SUFFIX}")
    }

    /// 任务栏工具提示：同歌曲信息行，超过 259 个 UTF-16 码元时截断并保留后缀
    fn tooltip_text(np: Option<&NowPlaying>) -> String {
        const MAX_UNITS: usize = 259;
        const SUFFIX: &str = " — Localplayer";
        let full = title_text(np);
        if full.encode_utf16().count() <= MAX_UNITS {
            return full;
        }
        let room = MAX_UNITS - SUFFIX.encode_utf16().count();
        format!("{}{SUFFIX}", clip_utf16(&full[..full.len() - SUFFIX.len()], room))
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct PxRect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct CoverLayout {
        artwork: PxRect,
        radius: i32,
    }

    /// 无封面占位的布局：透明底上居中圆角方形图标，宽高较小值内留约 5% 边距、圆角按边长 8%。
    /// 有封面时不用此布局（封面铺满整个位图）；尺寸过小时返回 None 回退默认窗口预览。
    fn layout_placeholder(w: i32, h: i32) -> Option<CoverLayout> {
        let side = w.min(h);
        if side < 16 {
            return None;
        }
        let margin = ((side * ARTWORK_MARGIN_PERCENT + 50) / 100).max(1);
        let cover = side - 2 * margin;
        if cover < 12 {
            return None;
        }
        let radius = (cover * ARTWORK_RADIUS_PERCENT / 100)
            .clamp(2, ARTWORK_RADIUS_MAX)
            .min(cover / 2);
        Some(CoverLayout {
            artwork: PxRect {
                x: (w - cover) / 2,
                y: (h - cover) / 2,
                w: cover,
                h: cover,
            },
            radius,
        })
    }

    /// WM_DWMSENDICONICTHUMBNAIL 的 lParam：HIWORD 为最大宽度，LOWORD 为最大高度
    fn thumbnail_size(lparam: isize) -> Option<(i32, i32)> {
        let w = ((lparam as usize >> 16) & 0xFFFF) as i32;
        let h = (lparam as usize & 0xFFFF) as i32;
        (w > 0 && h > 0).then_some((w, h))
    }

    /// 悬停实时预览位图尺寸：不超过客户区（DWM 要求），过大时按比例缩到最长边 1920
    fn live_preview_size(cw: i32, ch: i32) -> Option<(i32, i32)> {
        if cw <= 0 || ch <= 0 {
            return None;
        }
        if cw.max(ch) <= LIVE_PREVIEW_MAX_SIDE {
            return Some((cw, ch));
        }
        let (w, h) = fit_within(
            cw as u32,
            ch as u32,
            LIVE_PREVIEW_MAX_SIDE as u32,
            LIVE_PREVIEW_MAX_SIDE as u32,
        );
        Some((w.max(1) as i32, h.max(1) as i32))
    }

    #[derive(Clone)]
    struct Rgba {
        w: u32,
        h: u32,
        px: Vec<u8>,
    }

    /// 等比缩放到 max_w × max_h 以内（完整显示、不裁切、不拉伸）
    fn fit_within(cw: u32, ch: u32, max_w: u32, max_h: u32) -> (u32, u32) {
        if cw == 0 || ch == 0 || max_w == 0 || max_h == 0 {
            return (0, 0);
        }
        let scale = (max_w as u64 * 1000 / cw as u64).min(max_h as u64 * 1000 / ch as u64);
        let w = ((cw as u64 * scale + 500) / 1000).clamp(1, max_w as u64) as u32;
        let h = ((ch as u64 * scale + 500) / 1000).clamp(1, max_h as u64) as u32;
        (w, h)
    }

    fn decode_rgba(bytes: &[u8]) -> Option<Rgba> {
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = (img.width(), img.height());
        (w > 0 && h > 0).then(|| Rgba {
            w,
            h,
            px: img.into_raw(),
        })
    }

    fn resize_rgba(src: &Rgba, w: u32, h: u32) -> Option<Rgba> {
        if w == 0 || h == 0 {
            return None;
        }
        if src.w == w && src.h == h {
            return Some(src.clone());
        }
        let opaque = src.px.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
        let mut data = src.px.clone();
        // imageops::resize 对直通 RGBA 独立插值 RGB 与 alpha，透明边缘会发黑；先预乘 alpha
        if !opaque {
            for p in data.as_chunks_mut::<4>().0 {
                let a = p[3] as u32;
                for v in &mut p[..3] {
                    *v = ((*v as u32 * a + 127) / 255) as u8;
                }
            }
        }
        let img = image::RgbaImage::from_raw(src.w, src.h, data)?;
        let mut out = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle).into_raw();
        if !opaque {
            for p in out.as_chunks_mut::<4>().0 {
                let a = p[3] as u32;
                if a == 0 {
                    p[0] = 0;
                    p[1] = 0;
                    p[2] = 0;
                } else if a < 255 {
                    for v in &mut p[..3] {
                        *v = ((*v as u32 * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
        }
        Some(Rgba {
            w,
            h,
            px: out,
        })
    }

    /// 透明底方形封面槽：居中放置已缩放的内容（非方形图片上下或左右留透明边）
    fn make_tile(size: u32, content: &Rgba) -> Rgba {
        let mut px = vec![0u8; (size as usize) * (size as usize) * 4];
        let ox = size.saturating_sub(content.w) / 2;
        let oy = size.saturating_sub(content.h) / 2;
        for y in 0..content.h.min(size) {
            for x in 0..content.w.min(size) {
                let dx = ox + x;
                let dy = oy + y;
                if dx >= size || dy >= size {
                    continue;
                }
                let si = ((y * content.w + x) * 4) as usize;
                let di = ((dy * size + dx) * 4) as usize;
                px[di..di + 4].copy_from_slice(&content.px[si..si + 4]);
            }
        }
        Rgba {
            w: size,
            h: size,
            px,
        }
    }

    /// 圆角矩形覆盖率（0..=255）：仅四角区域做 4×4 超采样，其余全不透明
    fn rounded_alpha(x: i32, y: i32, w: i32, h: i32, r: i32) -> u8 {
        let r = r.min(w.min(h) / 2);
        if r <= 0 {
            return 255;
        }
        let near_x = x < r || x >= w - r;
        let near_y = y < r || y >= h - r;
        if !(near_x && near_y) {
            return 255;
        }
        let mut hits = 0u32;
        for sy in 0..4 {
            for sx in 0..4 {
                let fx = x as f32 + (sx as f32 + 0.5) / 4.0;
                let fy = y as f32 + (sy as f32 + 0.5) / 4.0;
                let qx = fx.clamp(r as f32, (w - r) as f32);
                let qy = fy.clamp(r as f32, (h - r) as f32);
                let (dx, dy) = (fx - qx, fy - qy);
                if dx * dx + dy * dy <= (r * r) as f32 {
                    hits += 1;
                }
            }
        }
        (hits * 255 / 16) as u8
    }

    /// 把 RGBA 方形封面槽按圆角写入透明底 BGRA 帧，输出预乘 alpha（背景保持全 0）
    fn blit_rounded_tile(frame: &mut [u8], fw: i32, fh: i32, rect: PxRect, radius: i32, tile: &Rgba) {
        for ty in 0..rect.h.min(tile.h as i32) {
            for tx in 0..rect.w.min(tile.w as i32) {
                let x = rect.x + tx;
                let y = rect.y + ty;
                if x < 0 || y < 0 || x >= fw || y >= fh {
                    continue;
                }
                let mask = rounded_alpha(tx, ty, rect.w, rect.h, radius) as u32;
                if mask == 0 {
                    continue;
                }
                let si = ((ty as u32 * tile.w + tx as u32) * 4) as usize;
                let sa = tile.px[si + 3] as u32 * mask / 255;
                if sa == 0 {
                    continue;
                }
                let di = ((y as u32 * fw as u32 + x as u32) * 4) as usize;
                // tile RGBA → 预乘 BGRA
                frame[di] = ((tile.px[si + 2] as u32 * sa + 127) / 255) as u8;
                frame[di + 1] = ((tile.px[si + 1] as u32 * sa + 127) / 255) as u8;
                frame[di + 2] = ((tile.px[si] as u32 * sa + 127) / 255) as u8;
                frame[di + 3] = sa as u8;
            }
        }
    }

    /// 按封面自身比例等比缩放、完整显示不裁切，并贴满一个方向。返回封面在目标 w×h 内的
    /// 矩形 (x, y, fw, fh)：封面相对更宽（含等比例）时宽度铺满 dst_w、上下按比例居中；
    /// 相对更高时高度铺满 dst_h、左右按比例居中；等比例时恰好填满整个目标。
    fn fit_fill_rect(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Option<(i32, i32, u32, u32)> {
        if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
            return None;
        }
        let (fw, fh) = if src_w as u64 * dst_h as u64 >= dst_w as u64 * src_h as u64 {
            // 封面相对更宽或等比例：宽度铺满，高度按比例（不裁切、不拉伸）
            let fh = ((src_h as u64 * dst_w as u64 + src_w as u64 / 2) / src_w as u64)
                .clamp(1, dst_h as u64) as u32;
            (dst_w, fh)
        } else {
            // 封面相对更高：高度铺满，宽度按比例
            let fw = ((src_w as u64 * dst_h as u64 + src_h as u64 / 2) / src_h as u64)
                .clamp(1, dst_w as u64) as u32;
            (fw, dst_h)
        };
        Some((
            ((dst_w - fw) / 2) as i32,
            ((dst_h - fh) / 2) as i32,
            fw,
            fh,
        ))
    }

    /// 纯函数：按封面原比例等比缩放、贴满一个方向（不裁切），居中放置；其余区域透明
    /// （预乘 BGRA 全 0），封面像素按预乘 alpha 写入
    fn compose_cover_fit(w: i32, h: i32, img: &Rgba) -> Option<Vec<u8>> {
        let (ox, oy, fw, fh) = fit_fill_rect(img.w, img.h, w as u32, h as u32)?;
        let resized = resize_rgba(img, fw, fh)?;
        let mut frame = vec![0u8; (w as usize) * (h as usize) * 4];
        for ty in 0..fh as i32 {
            for tx in 0..fw as i32 {
                let x = ox + tx;
                let y = oy + ty;
                if x < 0 || y < 0 || x >= w || y >= h {
                    continue;
                }
                let si = ((ty as u32 * fw + tx as u32) * 4) as usize;
                let a = resized.px[si + 3] as u32;
                if a == 0 {
                    continue;
                }
                let di = ((y as u32 * w as u32 + x as u32) * 4) as usize;
                frame[di] = ((resized.px[si + 2] as u32 * a + 127) / 255) as u8;
                frame[di + 1] = ((resized.px[si + 1] as u32 * a + 127) / 255) as u8;
                frame[di + 2] = ((resized.px[si] as u32 * a + 127) / 255) as u8;
                frame[di + 3] = a as u8;
            }
        }
        Some(frame)
    }

    /// 纯函数：透明底（预乘 BGRA 全 0）+ 占位方形槽居中，位图内不画文字
    fn compose_placeholder(w: i32, h: i32, layout: &CoverLayout, tile: &Rgba) -> Vec<u8> {
        let mut frame = vec![0u8; (w as usize) * (h as usize) * 4];
        blit_rounded_tile(&mut frame, w, h, layout.artwork, layout.radius, tile);
        frame
    }

    fn placeholder_image() -> Option<Arc<Rgba>> {
        PLACEHOLDER
            .get_or_init(|| decode_rgba(PLACEHOLDER_ICON_PNG).map(Arc::new))
            .clone()
    }

    fn decode_cover(name: &str, covers_dir: &Path) -> Option<Arc<Rgba>> {
        // 封面文件名由扫描生成（hash.ext）；拒绝路径分隔符以防万一
        if name.is_empty() || name.contains(['/', '\\']) || name.contains("..") {
            return None;
        }
        let mut cache = COVER_CACHE.lock().unwrap();
        if let Some((cached, img)) = cache.as_ref() {
            if cached == name {
                return img.clone();
            }
        }
        let img = std::fs::read(covers_dir.join(name))
            .ok()
            .and_then(|bytes| decode_rgba(&bytes))
            .map(Arc::new);
        *cache = Some((name.to_string(), img.clone()));
        img
    }

    /// 占位方形槽：透明底居中放置内嵌应用图标（等比缩放，不裁切、不铺满）
    fn placeholder_tile(size: u32) -> Rgba {
        if let Some(icon) = placeholder_image() {
            let (iw, ih) = fit_within(icon.w, icon.h, size, size);
            if let Some(resized) = resize_rgba(&icon, iw, ih) {
                return make_tile(size, &resized);
            }
        }
        // 理论上不可达（图标已内嵌）：琥珀色纯色兜底
        let accent = Rgba {
            w: size,
            h: size,
            px: [0xfb, 0xbf, 0x24, 0xff].repeat((size as usize) * (size as usize)),
        };
        make_tile(size, &accent)
    }

    /// 生成 32bpp 位图：有封面时按封面比例等比缩放、贴满一个方向（不裁切，其余区域透明）；
    /// 无封面/缺失/损坏时透明底居中显示占位图标。调用方用完后 `DeleteObject`
    unsafe fn render_cover_bitmap(
        cover: Option<&str>,
        covers_dir: &Path,
        w: i32,
        h: i32,
    ) -> Option<HBITMAP> {
        if w <= 0 || h <= 0 || w > 8192 || h > 8192 {
            return None;
        }
        let frame = cover
            .and_then(|name| decode_cover(name, covers_dir))
            .and_then(|img| compose_cover_fit(w, h, &img))
            .or_else(|| {
                let layout = layout_placeholder(w, h)?;
                let tile = placeholder_tile(layout.artwork.w as u32);
                Some(compose_placeholder(w, h, &layout, &tile))
            })?;

        let hdc = CreateCompatibleDC(None);
        if hdc.0.is_null() {
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = ptr::null_mut();
        let hbm = match CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) if !bits.is_null() => b,
            Ok(b) => {
                let _ = DeleteObject(HGDIOBJ(b.0));
                let _ = DeleteDC(hdc);
                return None;
            }
            Err(_) => {
                let _ = DeleteDC(hdc);
                return None;
            }
        };
        ptr::copy_nonoverlapping(frame.as_ptr(), bits as *mut u8, frame.len());
        let _ = DeleteDC(hdc);
        Some(hbm)
    }

    // ---------- DWM 状态与同步 ----------

    /// 开启/关闭 iconic representation；关闭后 DWM 回退默认窗口截图预览
    unsafe fn apply_iconic_state(hwnd: HWND, on: bool) {
        let value: i32 = if on { 1 } else { 0 };
        let ptr = (&value as *const i32).cast::<c_void>();
        let size = std::mem::size_of::<i32>() as u32;
        let force = DwmSetWindowAttribute(hwnd, DWMWA_FORCE_ICONIC_REPRESENTATION, ptr, size);
        let has = DwmSetWindowAttribute(hwnd, DWMWA_HAS_ICONIC_BITMAP, ptr, size);
        if on && (force.is_err() || has.is_err()) && !DWM_WARNED.swap(true, Ordering::SeqCst) {
            eprintln!("任务栏缩略图：DWM 图标化属性设置失败，回退默认窗口预览");
        }
        let _ = DwmInvalidateIconicBitmaps(hwnd);
    }

    fn set_tooltip(hwnd: HWND, text: &str) {
        let z = wide_z(text);
        let _ = with_taskbar(|tb| unsafe {
            let _ = tb.SetThumbnailTooltip(hwnd, PCWSTR(z.as_ptr()));
        });
    }

    /// 窗口标题交给系统绘制（任务栏按钮/缩略图上的歌曲信息不经位图）
    unsafe fn set_window_title(hwnd: HWND, text: &str) {
        let z = wide_z(text);
        let _ = SetWindowTextW(hwnd, PCWSTR(z.as_ptr()));
    }

    pub fn sync_track(current: Option<QueueTrack>) -> bool {
        let current = current.as_ref().map(NowPlaying::from_track);
        {
            let mut last = LAST_TRACK.lock().unwrap();
            if *last == current {
                return false;
            }
            *last = current.clone();
        }
        let hwnds: Vec<isize> = WINDOWS.lock().unwrap().iter().map(|e| e.hwnd).collect();
        let tip = tooltip_text(current.as_ref());
        let title = title_text(current.as_ref());
        for h in hwnds {
            let hwnd = HWND(h as *mut c_void);
            unsafe { apply_iconic_state(hwnd, current.is_some()) };
            set_tooltip(hwnd, &tip);
            unsafe { set_window_title(hwnd, &title) };
        }
        true
    }

    // ---------- 任务栏接口 ----------

    fn with_taskbar<R>(f: impl FnOnce(&ITaskbarList3) -> R) -> Option<R> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let uninit = hr.is_ok();
            let out = CoCreateInstance::<_, ITaskbarList3>(
                &TaskbarList,
                None::<&windows::core::IUnknown>,
                CLSCTX_ALL,
            )
            .ok()
            // ITaskbarList 要求先 HrInit 才能调用其它方法
            .and_then(|tb| tb.HrInit().ok().map(|_| f(&tb)));
            if uninit {
                CoUninitialize();
            }
            out
        }
    }

    fn tip(s: &str) -> [u16; 260] {
        let mut buf = [0u16; 260];
        for (slot, unit) in buf.iter_mut().zip(s.encode_utf16()) {
            *slot = unit;
        }
        buf
    }

    fn make_button(id: u32, icon: isize, tooltip: &str) -> THUMBBUTTON {
        THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: id,
            iBitmap: 0,
            hIcon: HICON(icon as *mut c_void),
            szTip: tip(tooltip),
            dwFlags: THBF_ENABLED,
        }
    }

    fn all_buttons(playing: bool) -> Option<[THUMBBUTTON; 3]> {
        let ic = icons()?;
        Some([
            make_button(BTN_PREV, ic.prev, "上一首"),
            make_button(
                BTN_PLAY,
                if playing { ic.pause } else { ic.play },
                if playing { "暂停" } else { "播放" },
            ),
            make_button(BTN_NEXT, ic.next, "下一首"),
        ])
    }

    fn add_buttons(hwnd: HWND, playing: bool) -> bool {
        let Some(buttons) = all_buttons(playing) else {
            return false;
        };
        let ok = with_taskbar(|tb| unsafe { tb.ThumbBarAddButtons(hwnd, &buttons).is_ok() })
            .unwrap_or(false);
        if let Some(entry) = WINDOWS
            .lock()
            .unwrap()
            .iter_mut()
            .find(|e| e.hwnd == hwnd.0 as isize)
        {
            entry.added = ok;
        }
        ok
    }

    fn update_play_button(hwnd: HWND, playing: bool) {
        let Some(ic) = icons() else {
            return;
        };
        let button = make_button(
            BTN_PLAY,
            if playing { ic.pause } else { ic.play },
            if playing { "暂停" } else { "播放" },
        );
        let _ = with_taskbar(|tb| unsafe {
            let _ = tb.ThumbBarUpdateButtons(hwnd, &[button]);
        });
    }

    fn taskbar_created_msg() -> u32 {
        *TASKBAR_CREATED_MSG.get_or_init(|| unsafe {
            let name: Vec<u16> = "TaskbarButtonCreated"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            RegisterWindowMessageW(PCWSTR(name.as_ptr()))
        })
    }

    // ---------- 注册与窗口子类化 ----------

    pub fn register(hwnd: isize, engine: Arc<PlayerEngine>) {
        let hwnd_w = HWND(hwnd as *mut c_void);
        let data = Box::into_raw(Box::new(SubclassData {
            engine: Arc::clone(&engine),
        }));
        let ok =
            unsafe { SetWindowSubclass(hwnd_w, Some(subclass_proc), SUBCLASS_ID, data as usize) };
        if !ok.as_bool() {
            unsafe { drop(Box::from_raw(data)) };
            eprintln!("任务栏缩略图按钮：子类化窗口失败");
            return;
        }
        {
            let mut ws = WINDOWS.lock().unwrap();
            if !ws.iter().any(|e| e.hwnd == hwnd) {
                ws.push(Entry { hwnd, added: false });
            }
        }
        add_buttons(hwnd_w, engine.is_playing());
        let current = engine.current_track().as_ref().map(NowPlaying::from_track);
        unsafe { apply_iconic_state(hwnd_w, current.is_some()) };
        set_tooltip(hwnd_w, &tooltip_text(current.as_ref()));
        unsafe { set_window_title(hwnd_w, &title_text(current.as_ref())) };
    }

    pub fn sync_playing(playing: bool) {
        let state = if playing { 2 } else { 1 };
        if LAST_PLAYING.swap(state, Ordering::SeqCst) == state {
            return;
        }
        let hwnds: Vec<isize> = WINDOWS
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.added)
            .map(|e| e.hwnd)
            .collect();
        for h in hwnds {
            update_play_button(HWND(h as *mut c_void), playing);
        }
    }

    unsafe extern "system" fn subclass_proc(
        hwnd: HWND,
        umsg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _uid: usize,
        refdata: usize,
    ) -> LRESULT {
        if refdata != 0 {
            let data = &*(refdata as *const SubclassData);
            let raw_hwnd = hwnd.0 as isize;

            if umsg == taskbar_created_msg() {
                if let Some(entry) = WINDOWS
                    .lock()
                    .unwrap()
                    .iter_mut()
                    .find(|e| e.hwnd == raw_hwnd)
                {
                    entry.added = false;
                }
                add_buttons(hwnd, data.engine.is_playing());
                // 资源管理器重启后补设工具提示、窗口标题与 iconic 属性（也顺带重试此前失败的请求）
                let current = data.engine.current_track().as_ref().map(NowPlaying::from_track);
                set_tooltip(hwnd, &tooltip_text(current.as_ref()));
                unsafe {
                    set_window_title(hwnd, &title_text(current.as_ref()));
                    apply_iconic_state(hwnd, current.is_some())
                };
                return LRESULT(0);
            }

            if umsg == WM_SHOWWINDOW && wparam.0 != 0 {
                let needs_add = WINDOWS
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|e| e.hwnd == raw_hwnd)
                    .map(|e| !e.added)
                    .unwrap_or(false);
                if needs_add {
                    add_buttons(hwnd, data.engine.is_playing());
                }
                // 隐藏期间切歌、迷你窗首次显示或此前缩略图失败：补设工具提示/窗口标题并重设 iconic 属性
                let current = data.engine.current_track().as_ref().map(NowPlaying::from_track);
                set_tooltip(hwnd, &tooltip_text(current.as_ref()));
                unsafe {
                    set_window_title(hwnd, &title_text(current.as_ref()));
                    apply_iconic_state(hwnd, current.is_some())
                };
            }

            if umsg == WM_DWMSENDICONICTHUMBNAIL {
                let Some(np) = data
                    .engine
                    .current_track()
                    .as_ref()
                    .map(NowPlaying::from_track)
                else {
                    // 无当前曲目：iconic 属性已关闭，交给默认处理
                    return DefSubclassProc(hwnd, umsg, wparam, lparam);
                };
                let rendered = thumbnail_size(lparam.0).and_then(|(w, h)| {
                    render_cover_bitmap(np.cover.as_deref(), data.engine.covers_dir(), w, h)
                });
                if let Some(hbm) = rendered {
                    let set = unsafe { DwmSetIconicThumbnail(hwnd, hbm, 0) };
                    let _ = unsafe { DeleteObject(HGDIOBJ(hbm.0)) };
                    if set.is_ok() {
                        return LRESULT(0);
                    }
                }
                // 有当前曲目但生成或提交失败：关闭 iconic 属性并回退默认窗口预览
                if !DWM_WARNED.swap(true, Ordering::SeqCst) {
                    eprintln!("任务栏缩略图：生成缩略图失败，回退默认窗口预览");
                }
                unsafe { apply_iconic_state(hwnd, false) };
                return DefSubclassProc(hwnd, umsg, wparam, lparam);
            }

            if umsg == WM_DWMSENDICONICLIVEPREVIEWBITMAP {
                let mut rc = RECT::default();
                let size = if unsafe { GetClientRect(hwnd, &mut rc) }.is_ok() {
                    live_preview_size(rc.right - rc.left, rc.bottom - rc.top)
                } else {
                    None
                };
                if let Some((w, h)) = size {
                    if let Some(np) = data
                        .engine
                        .current_track()
                        .as_ref()
                        .map(NowPlaying::from_track)
                    {
                        if let Some(hbm) = unsafe {
                            render_cover_bitmap(
                                np.cover.as_deref(),
                                data.engine.covers_dir(),
                                w,
                                h,
                            )
                        } {
                            let set =
                                unsafe { DwmSetIconicLivePreviewBitmap(hwnd, hbm, None, 0) };
                            let _ = unsafe { DeleteObject(HGDIOBJ(hbm.0)) };
                            if set.is_ok() {
                                return LRESULT(0);
                            }
                        }
                    }
                }
                return DefSubclassProc(hwnd, umsg, wparam, lparam);
            }

            if umsg == WM_COMMAND {
                let id = (wparam.0 & 0xFFFF) as u32;
                let code_w = ((wparam.0 >> 16) & 0xFFFF) as u32;
                let code_l = ((lparam.0 as usize >> 16) & 0xFFFF) as u32;
                if (code_w == THBN_CLICKED || code_l == THBN_CLICKED)
                    && matches!(id, BTN_PREV | BTN_PLAY | BTN_NEXT)
                {
                    match id {
                        BTN_PREV => {
                            let _ = data.engine.prev();
                        }
                        BTN_PLAY => {
                            let _ = data.engine.toggle();
                        }
                        BTN_NEXT => {
                            let _ = data.engine.next();
                        }
                        _ => {}
                    }
                    update_play_button(hwnd, data.engine.is_playing());
                    return LRESULT(0);
                }
            }

            if umsg == WM_NCDESTROY {
                WINDOWS.lock().unwrap().retain(|e| e.hwnd != raw_hwnd);
                let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
                drop(Box::from_raw(refdata as *mut SubclassData));
                return DefSubclassProc(hwnd, umsg, wparam, lparam);
            }
        }
        DefSubclassProc(hwnd, umsg, wparam, lparam)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn glyphs_keep_a_transparent_margin_and_differ() {
            let shapes: Vec<[[bool; 16]; 16]> =
                [Glyph::Prev, Glyph::Play, Glyph::Pause, Glyph::Next]
                    .into_iter()
                    .map(glyph_pixels)
                    .collect();
            for m in &shapes {
                let filled: usize = m.iter().flatten().filter(|&&v| v).count();
                // 字形外圈留 1px 给描边，可绘制区域在 1..=14
                for (y, row) in m.iter().enumerate() {
                    for (x, &filled) in row.iter().enumerate() {
                        if filled {
                            assert!(
                                (1..=14).contains(&x) && (1..=14).contains(&y),
                                "越界像素 {x},{y}"
                            );
                        }
                    }
                }
                assert!(filled >= 40, "字形过小：{filled}");
            }
            for i in 0..shapes.len() {
                for j in (i + 1)..shapes.len() {
                    assert_ne!(shapes[i], shapes[j], "字形 {i} 与 {j} 不应相同");
                }
            }
        }

        #[test]
        fn glyph_pixels_are_white_with_dark_outline_and_clear_background() {
            let px = fallback_bgra(Glyph::Play);
            let mut opaque = 0;
            let mut outline = 0;
            let mut clear = 0;
            let mut i = 0;
            while i < px.len() {
                match (px[i], px[i + 1], px[i + 2], px[i + 3]) {
                    (255, 255, 255, 255) => opaque += 1,
                    (0, 0, 0, 200) => outline += 1,
                    (0, 0, 0, 0) => clear += 1,
                    other => panic!("意外的像素值 {other:?}"),
                }
                i += 4;
            }
            assert!(opaque > 0 && outline > 0 && clear > 0);
        }

        #[test]
        fn media_glyph_codepoints_are_fixed() {
            assert_eq!(Glyph::Prev.codepoint(), 0xE892);
            assert_eq!(Glyph::Play.codepoint(), 0xE768);
            assert_eq!(Glyph::Pause.codepoint(), 0xE769);
            assert_eq!(Glyph::Next.codepoint(), 0xE893);
        }

        #[test]
        fn system_icon_font_renders_white_glyphs_or_falls_back() {
            unsafe {
                let mut chosen = None;
                for face in ICON_FONT_CANDIDATES {
                    if !face_has_media_glyphs(face) {
                        continue;
                    }
                    chosen = Some(face);
                    for glyph in ALL_GLYPHS {
                        let px = render_system_icon(glyph, face)
                            .unwrap_or_else(|| panic!("{face} 渲染 {glyph:?} 失败"));
                        let mut ink = 0;
                        let mut clear = 0;
                        let mut i = 0;
                        while i < px.len() {
                            let (b, g, r, a) = (px[i], px[i + 1], px[i + 2], px[i + 3]);
                            if a > 0 {
                                assert_eq!(
                                    (b, g, r),
                                    (255, 255, 255),
                                    "不透明/半透明字形像素须为白色"
                                );
                                ink += 1;
                            } else {
                                clear += 1;
                            }
                            i += 4;
                        }
                        assert!(ink > 0 && clear > 0, "{face} 的 {glyph:?} 墨迹或留白异常");
                    }
                    break;
                }
                // 不存在的字体名会被系统替换，实际字体名不匹配即拒绝
                assert!(!face_has_media_glyphs("Localplayer Missing Icon Font"));
                println!("system icon font: {chosen:?}");
                // 字体可用时产出字体图标；两种字体都不可用时走自绘回退，均须成功
                assert!(icons().is_some());
                assert!(fallback_icons().is_some(), "自绘回退必须可用");
            }
        }

        fn pixel_at(frame: &[u8], fw: i32, x: i32, y: i32) -> [u8; 4] {
            let i = ((y as usize) * (fw as usize) + x as usize) * 4;
            [frame[i], frame[i + 1], frame[i + 2], frame[i + 3]]
        }

        fn solid_rgba(w: u32, h: u32, c: [u8; 4]) -> Rgba {
            Rgba {
                w,
                h,
                px: c.repeat((w * h) as usize),
            }
        }

        fn np(title: &str, artist: &str) -> NowPlaying {
            NowPlaying {
                id: 1,
                title: title.into(),
                artist: artist.into(),
                cover: None,
            }
        }

        #[test]
        fn tooltip_and_title_show_track_then_fall_back() {
            assert_eq!(tooltip_text(None), "Localplayer");
            assert_eq!(title_text(None), "Localplayer");
            assert_eq!(
                tooltip_text(Some(&np("晴天", "周杰伦"))),
                "晴天 — 周杰伦 — Localplayer"
            );
            assert_eq!(
                title_text(Some(&np("晴天", "周杰伦"))),
                "晴天 — 周杰伦 — Localplayer"
            );
            assert_eq!(tooltip_text(Some(&np("晴天", "  "))), "晴天 — Localplayer");
            assert_eq!(title_text(Some(&np("晴天", "  "))), "晴天 — Localplayer");
            assert_eq!(
                tooltip_text(Some(&np("", "周杰伦"))),
                "周杰伦 — Localplayer"
            );
            assert_eq!(title_text(Some(&np(" ", ""))), "Localplayer");
            let long = "长".repeat(400);
            let tip = tooltip_text(Some(&np(&long, "艺术家")));
            assert!(
                tip.encode_utf16().count() <= 259,
                "工具提示过长：{}",
                tip.encode_utf16().count()
            );
            assert!(tip.ends_with(" — Localplayer"));
            assert!(tip.contains('…'));
            // 窗口标题不截断，与工具提示同一格式
            let title = title_text(Some(&np(&long, "艺术家")));
            assert!(title.starts_with(&long) && title.ends_with(" — 艺术家 — Localplayer"));
            // 代理对（emoji）按 UTF-16 码元计，且不会被截断成半个
            let emoji = "😀".repeat(300);
            let tip = tooltip_text(Some(&np(&emoji, "")));
            assert!(tip.encode_utf16().count() <= 259);
            assert!(tip.ends_with(" — Localplayer"));
            assert!(tip.starts_with('😀'));
        }

        #[test]
        fn layout_placeholder_centers_square_with_small_margin() {
            let sizes = [
                (296, 180),
                (320, 180),
                (280, 180),
                (280, 64),
                (240, 48),
                (160, 64),
                (160, 160),
                (64, 64),
                (48, 40),
                (1180, 760),
                (1920, 1080),
            ];
            for (w, h) in sizes {
                let l = layout_placeholder(w, h).unwrap_or_else(|| panic!("{w}x{h} 应可布局"));
                let a = l.artwork;
                assert_eq!(a.w, a.h, "{w}x{h} 封面应为正方形");
                assert_eq!(a.x, (w - a.w) / 2, "{w}x{h} 封面应水平居中");
                assert_eq!(a.y, (h - a.h) / 2, "{w}x{h} 封面应垂直居中");
                assert!(
                    a.x >= 0 && a.y >= 0 && a.x + a.w <= w && a.y + a.h <= h,
                    "{w}x{h} 越界：{a:?}"
                );
                assert!(l.radius >= 2 && l.radius <= a.w / 2, "{w}x{h} 圆角异常");
                // 每侧边距约为较小边的 5%（小尺寸按像素取整仍接近 4%–6%）
                let side = w.min(h);
                let margin = (side - a.w) / 2;
                let ratio = margin * 100 / side;
                assert!((4..=6).contains(&ratio), "{w}x{h} 边距比例异常：{ratio}%");
                assert!(a.w * 100 >= side * 88, "{w}x{h} 封面应尽量大：{}", a.w);
            }
            // 标准缩略图 296×180：162×162 居中，边距 9px，圆角 12
            let l = layout_placeholder(296, 180).unwrap();
            assert_eq!(l.artwork, PxRect { x: 67, y: 9, w: 162, h: 162 });
            assert_eq!(l.radius, 12);
            // 迷你窗 280×64：58×58 居中，边距 3px，圆角 4
            let l = layout_placeholder(280, 64).unwrap();
            assert_eq!(l.artwork, PxRect { x: 111, y: 3, w: 58, h: 58 });
            assert_eq!(l.radius, 4);
            // 实时预览 1180×760：684×684 居中，圆角封顶 18
            let l = layout_placeholder(1180, 760).unwrap();
            assert_eq!(l.artwork, PxRect { x: 248, y: 38, w: 684, h: 684 });
            assert_eq!(l.radius, 18);
            // 过小尺寸拒绝布局（回退默认预览）
            for (w, h) in [(0, 180), (296, 0), (12, 12), (15, 60), (60, 15), (-10, 100)] {
                assert!(layout_placeholder(w, h).is_none(), "{w}x{h} 应拒绝布局");
            }
        }

        #[test]
        fn fit_fill_rect_fills_one_side_by_cover_aspect() {
            // 横图（2:1）铺 296×180（1.64:1 更矮）：封面相对更宽 → 宽度铺满，上下居中透明
            assert_eq!(fit_fill_rect(600, 300, 296, 180), Some((0, 16, 296, 148)));
            // 横图（2:1）铺 280×64（4.375:1 更宽）：封面相对更高 → 高度铺满，左右居中透明
            assert_eq!(fit_fill_rect(600, 300, 280, 64), Some((76, 0, 128, 64)));
            // 4:1 横图铺 296×180：宽度铺满
            assert_eq!(fit_fill_rect(1600, 400, 296, 180), Some((0, 53, 296, 74)));
            // 竖图（1:2）铺 296×180：高度铺满，左右居中透明
            assert_eq!(fit_fill_rect(300, 600, 296, 180), Some((103, 0, 90, 180)));
            // 竖图（1:2）铺 280×64：高度铺满
            assert_eq!(fit_fill_rect(300, 600, 280, 64), Some((124, 0, 32, 64)));
            // 方图铺横向目标：高度铺满，左右居中透明
            assert_eq!(fit_fill_rect(512, 512, 296, 180), Some((58, 0, 180, 180)));
            assert_eq!(fit_fill_rect(512, 512, 280, 64), Some((108, 0, 64, 64)));
            // 等比例：整个铺满
            assert_eq!(fit_fill_rect(512, 512, 160, 160), Some((0, 0, 160, 160)));
            assert_eq!(fit_fill_rect(1920, 1080, 320, 180), Some((0, 0, 320, 180)));
            assert_eq!(fit_fill_rect(296, 180, 296, 180), Some((0, 0, 296, 180)));
            // 任意尺寸组合：贴满一边、不越界、不裁切、居中、比例保持（四舍五入误差内）
            let sources = [(600, 300), (300, 600), (512, 512), (1000, 800), (17, 3), (3, 17)];
            let targets = [(296, 180), (280, 64), (240, 48), (1180, 760), (100, 100)];
            for (sw, sh) in sources {
                for (dw, dh) in targets {
                    let (x, y, fw, fh) = fit_fill_rect(sw, sh, dw, dh).unwrap();
                    assert!(x >= 0 && y >= 0 && fw >= 1 && fh >= 1);
                    assert!(x + fw as i32 <= dw as i32 && y + fh as i32 <= dh as i32);
                    let wide = sw as u64 * dh as u64 >= dw as u64 * sh as u64;
                    if wide {
                        assert_eq!(fw, dw, "{sw}x{sh}→{dw}x{dh} 宽图应左右贴边");
                        assert_eq!(x, 0);
                        assert!((2 * y + fh as i32 - dh as i32).abs() <= 1, "{sw}x{sh}→{dw}x{dh} 纵向应居中");
                    } else {
                        assert_eq!(fh, dh, "{sw}x{sh}→{dw}x{dh} 竖图应上下贴边");
                        assert_eq!(y, 0);
                        assert!((2 * x + fw as i32 - dw as i32).abs() <= 1, "{sw}x{sh}→{dw}x{dh} 横向应居中");
                    }
                    // 等比（不拉伸）：缩放后宽高比与原图一致（取整误差内）
                    let err = (fw as i64 * sh as i64 - fh as i64 * sw as i64).abs();
                    assert!(
                        err <= sw.max(sh) as i64,
                        "{sw}x{sh}→{dw}x{dh} 比例偏差：{fw}x{fh}"
                    );
                    // 被贴满的一边不裁切另一维度：缩放后的另一边不超过目标
                    assert!(fw <= dw && fh <= dh);
                }
            }
            assert_eq!(fit_fill_rect(0, 100, 10, 10), None);
            assert_eq!(fit_fill_rect(100, 0, 10, 10), None);
            assert_eq!(fit_fill_rect(100, 100, 0, 10), None);
            assert_eq!(fit_fill_rect(100, 100, 10, 0), None);
        }

        #[test]
        fn compose_cover_fit_fills_one_side_with_transparent_rest_and_no_crop() {
            // 横图（2:1）铺 296×180：宽度贴边、上下各 16px 透明，不裁切左右边缘
            let mut wide = Vec::new();
            for _y in 0..50 {
                for x in 0..100 {
                    let c = if x < 10 {
                        [200, 0, 0, 255] // 左边缘红
                    } else if x >= 90 {
                        [0, 0, 200, 255] // 右边缘蓝
                    } else {
                        [0, 180, 0, 255] // 中间绿
                    };
                    wide.extend_from_slice(&c);
                }
            }
            let wide = Rgba { w: 100, h: 50, px: wide };
            let frame = compose_cover_fit(296, 180, &wide).unwrap();
            for y in 0..180 {
                for x in 0..296 {
                    let p = pixel_at(&frame, 296, x, y);
                    if (16..164).contains(&y) {
                        assert_eq!(p[3], 255, "({x},{y}) 封面区内应不透明：{p:?}");
                    } else {
                        assert_eq!(p, [0, 0, 0, 0], "({x},{y}) 上下透明区应全 0");
                    }
                }
            }
            let left = pixel_at(&frame, 296, 0, 90);
            let right = pixel_at(&frame, 296, 295, 90);
            let mid = pixel_at(&frame, 296, 148, 90);
            assert!(left[2] > 170 && left[0] < 30, "左边缘应保留红（无裁切）：{left:?}");
            assert!(right[0] > 170 && right[2] < 30, "右边缘应保留蓝（无裁切）：{right:?}");
            assert!(mid[1] > 150 && mid[0] < 30 && mid[2] < 30, "中部应为绿：{mid:?}");

            // 竖图（1:2）铺 296×180：高度贴边、左右各 103px 透明，不裁切上下边缘
            let mut tall = Vec::new();
            for y in 0..100 {
                for _x in 0..50 {
                    let c = if y < 10 {
                        [200, 0, 0, 255] // 顶边缘红
                    } else if y >= 90 {
                        [0, 0, 200, 255] // 底边缘蓝
                    } else {
                        [0, 180, 0, 255]
                    };
                    tall.extend_from_slice(&c);
                }
            }
            let tall = Rgba { w: 50, h: 100, px: tall };
            let frame = compose_cover_fit(296, 180, &tall).unwrap();
            for y in 0..180 {
                for x in 0..296 {
                    let p = pixel_at(&frame, 296, x, y);
                    if (103..193).contains(&x) {
                        assert_eq!(p[3], 255, "({x},{y}) 封面区内应不透明：{p:?}");
                    } else {
                        assert_eq!(p, [0, 0, 0, 0], "({x},{y}) 左右透明区应全 0");
                    }
                }
            }
            let top = pixel_at(&frame, 296, 148, 0);
            let bottom = pixel_at(&frame, 296, 148, 179);
            assert!(top[2] > 170 && top[0] < 30, "顶边缘应保留红（无裁切）：{top:?}");
            assert!(bottom[0] > 170 && bottom[2] < 30, "底边缘应保留蓝（无裁切）：{bottom:?}");

            // 方图铺 280×64：高度贴边（64×64），左右各 108px 透明
            let square = solid_rgba(64, 64, [200, 40, 20, 255]);
            let frame = compose_cover_fit(280, 64, &square).unwrap();
            assert_eq!(pixel_at(&frame, 280, 0, 32), [0, 0, 0, 0]);
            assert_eq!(pixel_at(&frame, 280, 107, 32), [0, 0, 0, 0]);
            assert_eq!(pixel_at(&frame, 280, 108, 0), [20, 40, 200, 255]);
            assert_eq!(pixel_at(&frame, 280, 171, 63), [20, 40, 200, 255]);
            assert_eq!(pixel_at(&frame, 280, 172, 32), [0, 0, 0, 0]);

            // 等比例：整个铺满、无透明区
            let same = solid_rgba(32, 18, [200, 40, 20, 255]);
            let frame = compose_cover_fit(320, 180, &same).unwrap();
            for chunk in frame.as_chunks::<4>().0 {
                assert_eq!(*chunk, [20, 40, 200, 255], "等比例应整幅铺满");
            }
            // 所有输出像素均为有效预乘 alpha
            let frame = compose_cover_fit(296, 180, &wide).unwrap();
            for chunk in frame.as_chunks::<4>().0 {
                assert!(chunk[0] <= chunk[3] && chunk[1] <= chunk[3] && chunk[2] <= chunk[3]);
            }
            // 非法尺寸
            assert!(compose_cover_fit(0, 50, &wide).is_none());
            assert!(compose_cover_fit(50, 0, &wide).is_none());
        }

        #[test]
        fn dwm_request_sizes_parse_and_clamp() {
            assert_eq!(thumbnail_size(((296isize) << 16) | 180), Some((296, 180)));
            assert_eq!(thumbnail_size(((1024isize) << 16) | 768), Some((1024, 768)));
            assert_eq!(thumbnail_size(0), None);
            assert_eq!(thumbnail_size(180), None);
            assert_eq!(thumbnail_size(296 << 16), None);

            assert_eq!(live_preview_size(1180, 760), Some((1180, 760)));
            assert_eq!(live_preview_size(280, 64), Some((280, 64)));
            assert_eq!(live_preview_size(3840, 2160), Some((1920, 1080)));
            assert_eq!(live_preview_size(1080, 3840), Some((540, 1920)));
            assert_eq!(live_preview_size(0, 100), None);
            assert_eq!(live_preview_size(100, -1), None);
        }

        #[test]
        fn fit_within_preserves_aspect_without_crop_or_stretch() {
            assert_eq!(fit_within(1000, 500, 160, 160), (160, 80));
            assert_eq!(fit_within(500, 1000, 160, 160), (80, 160));
            assert_eq!(fit_within(512, 512, 160, 160), (160, 160));
            assert_eq!(fit_within(30, 20, 160, 160), (160, 107));
            assert_eq!(fit_within(0, 10, 160, 160), (0, 0));
        }

        #[test]
        fn resize_rgba_premultiplies_transparent_edges() {
            // 左列不透明琥珀色 + 右列全透明黑；缩成 1×1 后半透明像素应保持琥珀色而非发黑
            let mut px = Vec::new();
            for _y in 0..2 {
                for x in 0..4 {
                    if x < 2 {
                        px.extend_from_slice(&[251, 191, 36, 255]);
                    } else {
                        px.extend_from_slice(&[0, 0, 0, 0]);
                    }
                }
            }
            let src = Rgba { w: 4, h: 2, px };
            let out = resize_rgba(&src, 1, 1).unwrap();
            let (r, g, b, a) = (out.px[0], out.px[1], out.px[2], out.px[3]);
            assert!(a > 60 && a < 200, "alpha 应在半透明区间：{a}");
            assert!(r > 220 && g > 160 && b > 20, "预乘插值后应保持原色：{r},{g},{b}");
            // 全不透明图片走原路径，结果不受影响
            let opaque = solid_rgba(4, 4, [200, 30, 40, 255]);
            assert_eq!(resize_rgba(&opaque, 2, 2).unwrap().px, [200, 30, 40, 255].repeat(4));
        }

        #[test]
        fn make_tile_keeps_transparent_background_and_centers_content() {
            let content = solid_rgba(160, 80, [200, 40, 20, 255]);
            let tile = make_tile(160, &content);
            assert_eq!((tile.w, tile.h), (160, 160));
            assert_eq!(&tile.px[0..4], &[0, 0, 0, 0]);
            let mid = (80 * 160 + 80) * 4;
            assert_eq!(&tile.px[mid..mid + 4], &[200, 40, 20, 255]);
            let bottom = (159 * 160 + 80) * 4;
            assert_eq!(&tile.px[bottom..bottom + 4], &[0, 0, 0, 0]);

            // 半透明内容原样保留（直通 alpha，交由合成阶段预乘）
            let icon = solid_rgba(80, 80, [1, 2, 3, 128]);
            let centered = make_tile(100, &icon);
            assert_eq!(&centered.px[0..4], &[0, 0, 0, 0]);
            let i = (50 * 100 + 50) * 4;
            assert_eq!(&centered.px[i..i + 4], &[1, 2, 3, 128]);
        }

        #[test]
        fn compose_placeholder_is_transparent_with_centered_rounded_icon() {
            let layout = layout_placeholder(296, 180).unwrap();
            let tile = solid_rgba(
                layout.artwork.w as u32,
                layout.artwork.h as u32,
                [0xfb, 0xbf, 0x24, 0xff],
            );
            let frame = compose_placeholder(296, 180, &layout, &tile);
            // 四角与封面外全部透明（背景为预乘 BGRA 全 0）
            for (x, y) in [(0, 0), (295, 0), (0, 179), (295, 179), (10, 170), (290, 20)] {
                assert_eq!(pixel_at(&frame, 296, x, y), [0, 0, 0, 0], "({x},{y}) 应透明");
            }
            let a = layout.artwork;
            let cover_bgra = [0x24, 0xbf, 0xfb, 0xff];
            // 圆角切掉的角像素透明；直边内侧与中心是封面原色
            assert_eq!(pixel_at(&frame, 296, a.x, a.y), [0, 0, 0, 0]);
            assert_eq!(
                pixel_at(&frame, 296, a.x + layout.radius, a.y),
                cover_bgra
            );
            assert_eq!(
                pixel_at(&frame, 296, a.x + a.w / 2, a.y + a.h / 2),
                cover_bgra
            );
            // 圆角抗锯齿过渡像素为预乘 alpha（RGB 通道不超过 alpha）
            let mut blended = 0;
            for dy in 0..layout.radius.min(10) {
                for dx in 0..layout.radius.min(10) {
                    let p = pixel_at(&frame, 296, a.x + dx, a.y + dy);
                    if p[3] > 0 && p[3] < 255 {
                        blended += 1;
                        assert!(
                            p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3],
                            "非预乘像素 {p:?}"
                        );
                    }
                }
            }
            assert!(blended > 0, "圆角应有半透明抗锯齿像素");
            // 无文字区：封面矩形之外（原底部文字区）全部为 0
            for y in 0..180 {
                for x in 0..296 {
                    let inside = x >= a.x && x < a.x + a.w && y >= a.y && y < a.y + a.h;
                    if !inside {
                        assert_eq!(
                            pixel_at(&frame, 296, x, y),
                            [0, 0, 0, 0],
                            "封面外 ({x},{y}) 应有像素"
                        );
                    }
                }
            }
        }

        #[test]
        fn placeholder_and_cover_decoding_handle_missing_corrupt_and_traversal() {
            let dir = tempfile::tempdir().unwrap();
            let cover_path = dir.path().join("valid-test-cover.png");
            let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 30, 40, 255]));
            let mut bytes = Vec::new();
            image::DynamicImage::ImageRgba8(img)
                .write_to(
                    &mut std::io::Cursor::new(&mut bytes),
                    image::ImageFormat::Png,
                )
                .unwrap();
            std::fs::write(&cover_path, &bytes).unwrap();
            std::fs::write(dir.path().join("corrupt-test.jpg"), b"not an image").unwrap();

            let decoded = decode_cover("valid-test-cover.png", dir.path()).unwrap();
            assert_eq!((decoded.w, decoded.h), (8, 8));
            assert_eq!(&decoded.px[0..4], &[200, 30, 40, 255]);
            assert!(decode_cover("missing-test.jpg", dir.path()).is_none());
            assert!(decode_cover("corrupt-test.jpg", dir.path()).is_none());
            // 封面名不允许路径分隔符
            assert!(decode_cover("../escape.jpg", dir.path()).is_none());
            assert!(decode_cover("sub\\cover.png", dir.path()).is_none());

            // 占位：透明底居中应用图标（左上透明角、中心不透明、不铺满）
            let placeholder = placeholder_tile(80);
            assert_eq!((placeholder.w, placeholder.h), (80, 80));
            assert_eq!(&placeholder.px[0..4], &[0, 0, 0, 0]);
            let center = (40 * 80 + 40) * 4;
            assert_ne!(&placeholder.px[center..center + 4], &[0, 0, 0, 0]);
            assert_eq!(placeholder.px[center + 3], 255);
            // 内嵌应用图标可解码且带透明角
            let icon = placeholder_image().expect("内嵌 icon.png 应可解码");
            assert_eq!((icon.w, icon.h), (512, 512));
            assert_eq!(icon.px[3], 0);
        }

        unsafe fn dib_pixels(hbm: HBITMAP, w: i32, h: i32) -> Vec<u8> {
            use windows::Win32::Graphics::Gdi::GetDIBits;
            let hdc = CreateCompatibleDC(None);
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let lines = GetDIBits(
                hdc,
                hbm,
                0,
                h as u32,
                Some(buf.as_mut_ptr().cast()),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(hdc);
            assert_eq!(lines, h);
            buf
        }

        #[test]
        fn render_cover_bitmap_fits_cover_by_aspect_without_crop() {
            unsafe {
                let dir = tempfile::tempdir().unwrap();
                let save = |name: &str, img: image::RgbaImage| {
                    image::DynamicImage::ImageRgba8(img)
                        .save(dir.path().join(name))
                        .unwrap();
                };
                // 方图（上绿下红渐变纯色即可）+ 横图 2:1（左红右蓝）+ 竖图 1:2（上绿下蓝）
                save(
                    "square-cover.png",
                    image::RgbaImage::from_pixel(128, 128, image::Rgba([200, 40, 20, 255])),
                );
                save(
                    "wide-cover.png",
                    image::RgbaImage::from_fn(100, 50, |x, _| {
                        if x < 50 {
                            image::Rgba([200, 0, 0, 255])
                        } else {
                            image::Rgba([0, 0, 200, 255])
                        }
                    }),
                );
                save(
                    "tall-cover.png",
                    image::RgbaImage::from_fn(50, 100, |_, y| {
                        if y < 50 {
                            image::Rgba([0, 180, 0, 255])
                        } else {
                            image::Rgba([0, 0, 200, 255])
                        }
                    }),
                );

                // 横图铺 296×180：宽度贴边（左右边缘不透明）、上下各 16px 透明
                let (w, h) = (296, 180);
                let hbm = render_cover_bitmap(Some("wide-cover.png"), dir.path(), w, h).unwrap();
                let buf = dib_pixels(hbm, w, h);
                let _ = DeleteObject(HGDIOBJ(hbm.0));
                for y in 0..h {
                    for x in 0..w {
                        let p = pixel_at(&buf, w, x, y);
                        if (16..164).contains(&y) {
                            assert_eq!(p[3], 255, "横图 ({x},{y}) 应不透明：{p:?}");
                        } else {
                            assert_eq!(p, [0, 0, 0, 0], "横图 ({x},{y}) 应透明");
                        }
                    }
                }
                let left = pixel_at(&buf, w, 0, 90);
                let right = pixel_at(&buf, w, w - 1, 90);
                assert!(left[2] > 170 && left[0] < 30, "横图左边缘应为红（贴左边）：{left:?}");
                assert!(right[0] > 170 && right[2] < 30, "横图右边缘应为蓝（贴右边）：{right:?}");

                // 竖图铺 296×180：高度贴边（上下边缘不透明）、左右各 103px 透明
                let hbm = render_cover_bitmap(Some("tall-cover.png"), dir.path(), w, h).unwrap();
                let buf = dib_pixels(hbm, w, h);
                let _ = DeleteObject(HGDIOBJ(hbm.0));
                for y in 0..h {
                    for x in 0..w {
                        let p = pixel_at(&buf, w, x, y);
                        if (103..193).contains(&x) {
                            assert_eq!(p[3], 255, "竖图 ({x},{y}) 应不透明：{p:?}");
                        } else {
                            assert_eq!(p, [0, 0, 0, 0], "竖图 ({x},{y}) 应透明");
                        }
                    }
                }
                let top = pixel_at(&buf, w, 148, 0);
                let bottom = pixel_at(&buf, w, 148, h - 1);
                assert!(top[1] > 150 && top[0] < 30 && top[2] < 30, "竖图顶边缘应为绿：{top:?}");
                assert!(bottom[0] > 170 && bottom[1] < 30, "竖图底边缘应为蓝：{bottom:?}");

                // 方图（等比例）铺 296×180→按高度 180×180 居中：左右透明；铺 160×160 正好
                let hbm = render_cover_bitmap(Some("square-cover.png"), dir.path(), w, h).unwrap();
                let buf = dib_pixels(hbm, w, h);
                let _ = DeleteObject(HGDIOBJ(hbm.0));
                for y in 0..h {
                    for x in 0..w {
                        let p = pixel_at(&buf, w, x, y);
                        if (58..238).contains(&x) {
                            assert_eq!(p, [20, 40, 200, 255], "方图 ({x},{y}) 应为封面色");
                        } else {
                            assert_eq!(p, [0, 0, 0, 0], "方图 ({x},{y}) 应透明");
                        }
                    }
                }
                let hbm = render_cover_bitmap(Some("square-cover.png"), dir.path(), 160, 160).unwrap();
                let buf = dib_pixels(hbm, 160, 160);
                let _ = DeleteObject(HGDIOBJ(hbm.0));
                for chunk in buf.as_chunks::<4>().0 {
                    assert_eq!(*chunk, [20, 40, 200, 255], "等比例目标应整幅铺满");
                }

                // 方图铺迷你窗 280×64：高度贴边（64×64 居中），左右透明
                let hbm = render_cover_bitmap(Some("square-cover.png"), dir.path(), 280, 64).unwrap();
                let buf = dib_pixels(hbm, 280, 64);
                let _ = DeleteObject(HGDIOBJ(hbm.0));
                assert_eq!(pixel_at(&buf, 280, 0, 0), [0, 0, 0, 0]);
                assert_eq!(pixel_at(&buf, 280, 107, 32), [0, 0, 0, 0]);
                assert_eq!(pixel_at(&buf, 280, 108, 0), [20, 40, 200, 255]);
                assert_eq!(pixel_at(&buf, 280, 171, 63), [20, 40, 200, 255]);
                assert_eq!(pixel_at(&buf, 280, 172, 32), [0, 0, 0, 0]);

                // 横图铺迷你窗 280×64（目标更宽）：高度贴边，左右透明
                let hbm = render_cover_bitmap(Some("wide-cover.png"), dir.path(), 280, 64).unwrap();
                let buf = dib_pixels(hbm, 280, 64);
                let _ = DeleteObject(HGDIOBJ(hbm.0));
                assert_eq!(pixel_at(&buf, 280, 0, 32)[3], 0);
                assert_eq!(pixel_at(&buf, 280, 75, 32)[3], 0);
                assert_eq!(pixel_at(&buf, 280, 76, 0)[3], 255);
                assert_eq!(pixel_at(&buf, 280, 203, 63)[3], 255);
                assert_eq!(pixel_at(&buf, 280, 204, 32)[3], 0);
            }
        }

        #[test]
        fn render_cover_bitmap_falls_back_to_transparent_placeholder() {
            unsafe {
                let dir = tempfile::tempdir().unwrap();
                std::fs::write(dir.path().join("corrupt-cover.jpg"), b"not an image").unwrap();
                for (w, h) in [(296, 180), (280, 64)] {
                    let layout = layout_placeholder(w, h).unwrap();
                    let a = layout.artwork;
                    let mut baseline: Option<Vec<u8>> = None;
                    for cover in [None, Some("corrupt-cover.jpg"), Some("missing-cover.png")] {
                        let hbm = render_cover_bitmap(cover, dir.path(), w, h).expect("应生成位图");
                        let buf = dib_pixels(hbm, w, h);
                        let _ = DeleteObject(HGDIOBJ(hbm.0));
                        // 四角透明（预乘 BGRA 全 0）
                        for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
                            assert_eq!(pixel_at(&buf, w, x, y), [0, 0, 0, 0], "{w}x{h} ({x},{y})");
                        }
                        // 占位方形槽之外全部透明：不铺满、无底色、无文字
                        for y in 0..h {
                            for x in 0..w {
                                let inside =
                                    x >= a.x && x < a.x + a.w && y >= a.y && y < a.y + a.h;
                                if !inside {
                                    assert_eq!(
                                        pixel_at(&buf, w, x, y),
                                        [0, 0, 0, 0],
                                        "{w}x{h} 占位槽外 ({x},{y}) 应透明"
                                    );
                                }
                            }
                        }
                        // 占位图标居中可见（中心不透明）
                        let c = pixel_at(&buf, w, a.x + a.w / 2, a.y + a.h / 2);
                        assert_eq!(c[3], 255, "{w}x{h} 占位中心应不透明：{c:?}");
                        assert!(c != [0, 0, 0, 0]);
                        // 所有像素都是有效预乘 alpha
                        for chunk in buf.as_chunks::<4>().0 {
                            assert!(
                                chunk[0] <= chunk[3]
                                    && chunk[1] <= chunk[3]
                                    && chunk[2] <= chunk[3],
                                "{w}x{h} 非预乘像素：{chunk:?}"
                            );
                        }
                        match &baseline {
                            None => baseline = Some(buf),
                            Some(base) => {
                                assert_eq!(&buf, base, "{w}x{h} 损坏/缺失封面应与无封面占位一致")
                            }
                        }
                    }
                }
                // 过小 / 非法尺寸拒绝渲染（走默认回退）
                assert!(render_cover_bitmap(None, dir.path(), 15, 60).is_none());
                assert!(render_cover_bitmap(None, dir.path(), 0, 180).is_none());
                assert!(render_cover_bitmap(None, dir.path(), 296, 0).is_none());
                assert!(render_cover_bitmap(None, dir.path(), 8193, 100).is_none());
            }
        }

        #[test]
        fn sync_track_without_windows_is_safe_and_deduplicates() {
            let track = QueueTrack {
                id: 99,
                path: "a.mp3".into(),
                title: "标题".into(),
                artist: "艺术家".into(),
                album: "".into(),
                cover: None,
                duration_ms: 0,
            };
            assert!(sync_track(Some(track.clone())), "首次曲目应触发刷新");
            assert!(!sync_track(Some(track.clone())), "相同曲目应去重");
            let mut other = track.clone();
            other.artist = "另一艺术家".into();
            assert!(sync_track(Some(other)), "艺术家变化应触发刷新");
            assert!(sync_track(None), "清空当前曲目应触发刷新");
            assert!(!sync_track(None), "无曲目重复同步应去重");
            assert_eq!(*LAST_TRACK.lock().unwrap(), None);
        }
    }
}
