//! Windows 任务栏缩略图按钮：上一首 / 播放暂停 / 下一首。
//!
//! 通过 `ITaskbarList3::ThumbBarAddButtons` 添加按钮，并子类化窗口过程接收
//! `WM_COMMAND`（`THBN_CLICKED`）。图标在运行时用 GDI 生成 16×16 ARGB 位图：
//! 优先用系统图标字体 `Segoe Fluent Icons` / `Segoe MDL2 Assets` 渲染白色字形；
//! 两种字体都不可用时回退为自绘字形（白色 + 深色描边）。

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

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::ptr;
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::{Arc, Mutex, OnceLock};

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject,
        DrawTextW, GetGlyphIndicesW, GetTextFaceW, SelectObject, SetBkMode, SetTextColor,
        ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CLIP_DEFAULT_PRECIS,
        DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER, DT_NOCLIP, DT_SINGLELINE,
        DT_VCENTER, FF_DONTCARE, FW_NORMAL, GGI_MARK_NONEXISTING_GLYPHS, HFONT, HGDIOBJ,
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
        CreateIconIndirect, DestroyIcon, RegisterWindowMessageW, HICON, ICONINFO, WM_COMMAND,
        WM_NCDESTROY, WM_SHOWWINDOW,
    };

    use crate::player::PlayerEngine;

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

    unsafe fn make_font(face_z: &[u16], height: i32) -> HFONT {
        CreateFontW(
            height,
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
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
        let hfont = make_font(&face_z, -16);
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
            let hfont = make_font(&face_z, height);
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
    }
}
