//! Thin OS layer for the bits gpui does not expose: window placement in screen
//! pixels, always-on-top toggling, click-through window regions, the global
//! cursor, autostart and UI language detection.
//!
//! Only Windows is implemented; other targets get inert fallbacks so the rest
//! of the code stays portable.

pub use imp::*;
pub use pet_space::Rect;

/// Opens a file or a folder as a double click would, without blocking. If no
/// program is set for the file, Windows asks which one to use.
pub async fn open_path(path: std::path::PathBuf) -> Result<(), String> {
    let (tx, rx) = futures::channel::oneshot::channel();
    // Its own thread: Windows may show a dialog, and that takes messages.
    std::thread::spawn(move || {
        let _ = tx.send(open_path_blocking(&path));
    });
    rx.await.unwrap_or_else(|_| Err("?".into()))
}

/// Moves and resizes a window so it ends exactly at `r`. Entering a monitor
/// with another scale makes gpui resize the window to what Windows suggests;
/// the second call, already on that monitor, has the last word.
/// Call it outside gpui updates (it re-enters the window procedure).
pub fn place_window(h: Handle, r: Rect) {
    for _ in 0..2 {
        if window_rect(h) != r {
            set_window_rect(h, r);
        }
    }
}

/// Parses the `BOTCITO_LAYOUT` file (debug builds): one monitor per line,
/// `left top right bottom  work-left work-top work-right work-bottom  scale`,
/// with the primary one first.
#[cfg(debug_assertions)]
fn parse_layout(text: &str) -> crate::monitors::Layout {
    let rect = |v: &[f32]| Rect {
        x: v[0] as i32,
        y: v[1] as i32,
        w: (v[2] - v[0]) as i32,
        h: (v[3] - v[1]) as i32,
    };
    crate::monitors::Layout(
        text.lines()
            .map(|l| {
                l.split_whitespace()
                    .filter_map(|n| n.parse().ok())
                    .collect::<Vec<f32>>()
            })
            .filter(|v| v.len() == 9)
            .enumerate()
            .map(|(i, v)| crate::monitors::Monitor {
                full: rect(&v[0..4]),
                work: rect(&v[4..8]),
                scale: v[8],
                primary: i == 0,
            })
            .collect(),
    )
}

#[cfg(windows)]
mod imp {
    use super::Rect;
    use crate::monitors::{Layout, Monitor};
    use crate::pet::Run;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, EnumDisplayMonitors, GetMonitorInfoW, HDC,
        HGDIOBJ, HMONITOR, MONITORINFO, RGN_OR, SetWindowRgn,
    };
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GWL_STYLE, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
        HWND_NOTOPMOST, HWND_TOPMOST, SM_SWAPBUTTON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, WS_CAPTION, WS_EX_NOACTIVATE,
        WS_POPUP, WS_THICKFRAME,
    };
    use windows::core::{PCWSTR, w};

    pub type Handle = isize;

    const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    const RUN_VALUE: PCWSTR = w!("Botcito");

    fn hwnd(h: Handle) -> HWND {
        HWND(h as *mut _)
    }

    pub fn handle_of(window: &gpui::Window) -> Option<Handle> {
        match HasWindowHandle::window_handle(window).ok()?.as_raw() {
            RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
            _ => None,
        }
    }

    /// Prepares the pet window:
    /// - `WS_POPUP`: gpui creates PopUp windows with style 0 (`WS_OVERLAPPED`), which
    ///   gets an 8px non-client frame that clips the content; a popup has none.
    /// - `WS_EX_NOACTIVATE`: clicking the pet does not steal focus from other apps.
    pub fn prepare_pet_window(h: Handle) {
        unsafe {
            let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize);
            let style = GetWindowLongPtrW(hwnd(h), GWL_STYLE);
            let style =
                (style & !((WS_CAPTION.0 | WS_THICKFRAME.0) as isize)) | WS_POPUP.0 as isize;
            SetWindowLongPtrW(hwnd(h), GWL_STYLE, style);
            SetWindowPos(
                hwnd(h),
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            )
            .ok();
        }
    }

    pub fn window_rect(h: Handle) -> Rect {
        let mut r = RECT::default();
        unsafe { GetWindowRect(hwnd(h), &mut r).ok() };
        rect_of(r)
    }

    pub fn move_window(h: Handle, x: i32, y: i32) {
        unsafe {
            SetWindowPos(
                hwnd(h),
                None,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .ok()
        };
    }

    pub fn set_window_rect(h: Handle, r: Rect) {
        unsafe {
            SetWindowPos(
                hwnd(h),
                None,
                r.x,
                r.y,
                r.w,
                r.h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
            .ok()
        };
    }

    pub fn set_topmost(h: Handle, topmost: bool) {
        let after = if topmost {
            HWND_TOPMOST
        } else {
            HWND_NOTOPMOST
        };
        unsafe {
            SetWindowPos(
                hwnd(h),
                Some(after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .ok()
        };
    }

    pub fn cursor_pos() -> (i32, i32) {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p).ok() };
        (p.x, p.y)
    }

    /// Whether the primary mouse button is currently held (honours swapped buttons).
    pub fn primary_button_down() -> bool {
        unsafe {
            let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
            let vk = if swapped { VK_RBUTTON } else { VK_LBUTTON };
            (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0
        }
    }

    fn rect_of(r: RECT) -> Rect {
        Rect {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        }
    }

    /// The active monitors, in a fixed order so two readings can be compared.
    pub fn monitors() -> Layout {
        use windows::Win32::Foundation::LPARAM;
        use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
        use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
        use windows::core::BOOL;

        // Debug builds: pretend another layout, read again on every call, so
        // plugging and unplugging can be tried without touching the displays.
        #[cfg(debug_assertions)]
        if let Some(path) = std::env::var_os("BOTCITO_LAYOUT") {
            return std::fs::read_to_string(path)
                .map(|s| super::parse_layout(&s))
                .unwrap_or_default();
        }

        unsafe extern "system" fn add(mon: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
            // SAFETY: `out` is the vector passed below, alive during the call.
            let out = unsafe { &mut *(out.0 as *mut Vec<Monitor>) };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(mon, &mut info) }.as_bool() {
                let (mut x, mut y) = (96, 96);
                let _ = unsafe { GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
                out.push(Monitor {
                    full: rect_of(info.rcMonitor),
                    work: rect_of(info.rcWork),
                    scale: x as f32 / 96.0,
                    primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
                });
            }
            true.into()
        }
        let mut found: Vec<Monitor> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(add),
                LPARAM(&mut found as *mut Vec<Monitor> as isize),
            );
        }
        found.sort_by_key(|m| (m.full.x, m.full.y));
        Layout(found)
    }

    pub fn set_visible(h: Handle, visible: bool) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow};
        unsafe {
            let _ = ShowWindow(hwnd(h), if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }

    /// Turns the "mouse goes through this window" behaviour of a window made with
    /// [`make_click_through`] on or off.
    pub fn set_click_through(h: Handle, through: bool) {
        use windows::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT;
        unsafe {
            let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
            let flag = WS_EX_TRANSPARENT.0 as isize;
            let new = if through { ex | flag } else { ex & !flag };
            if new != ex {
                SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, new);
            }
        }
    }

    /// Makes a window ignore the mouse entirely (clicks go to whatever is below)
    /// and keeps it out of the taskbar and Alt+Tab.
    pub fn make_click_through(h: Handle) {
        use windows::Win32::Foundation::COLORREF;
        use windows::Win32::UI::WindowsAndMessaging::{
            LWA_ALPHA, SetLayeredWindowAttributes, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
            WS_EX_TRANSPARENT,
        };
        unsafe {
            let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
            let extra =
                WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;
            SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, ex | extra as isize);
            let _ = SetLayeredWindowAttributes(hwnd(h), COLORREF(0), 255, LWA_ALPHA);
        }
    }

    /// Shows a menu at the cursor and waits until it closes, with every other
    /// window going on meanwhile. Call it outside gpui updates. A menu only
    /// closes with a click elsewhere if its window `h` is in front, so the
    /// program that was there loses the focus for that moment.
    pub fn show_menu(menu: &tray_icon::menu::Menu, h: Handle) {
        use tray_icon::menu::ContextMenu;
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};
        // SAFETY: `h` is the pet window, which lives as long as the program.
        unsafe {
            let front = GetForegroundWindow();
            menu.show_context_menu_for_hwnd(h, None);
            if GetForegroundWindow() == hwnd(h) && !front.is_invalid() {
                let _ = SetForegroundWindow(front);
            }
        }
    }

    /// Currently held modifier keys.
    pub fn modifiers_down() -> crate::config::Modifiers {
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
        };
        let down = |vk: u16| unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 };
        crate::config::Modifiers {
            ctrl: down(VK_CONTROL.0),
            alt: down(VK_MENU.0),
            shift: down(VK_SHIFT.0),
            meta: down(VK_LWIN.0) || down(VK_RWIN.0),
        }
    }

    /// Clips the window (drawing *and* hit-testing) to the given opaque runs, so
    /// clicks on transparent pixels fall through to whatever is below the pet.
    /// `runs` are in cell pixels; `sx`/`sy` map cell pixels to window pixels.
    pub fn set_window_region(h: Handle, runs: &[Run], sx: f32, sy: f32) {
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            // Merge identical runs on consecutive rows into taller rectangles.
            let mut rects: Vec<(u16, u16, u16, u16)> = Vec::new(); // (x0, x1, y0, y1)
            let mut open: Vec<(u16, u16, u16, u16)> = Vec::new();
            let mut i = 0;
            while i < runs.len() {
                let y = runs[i].0;
                let mut row = Vec::new();
                while i < runs.len() && runs[i].0 == y {
                    row.push((runs[i].1, runs[i].2));
                    i += 1;
                }
                let mut next_open = Vec::new();
                for (x0, x1) in row {
                    if let Some(pos) = open.iter().position(|r| r.0 == x0 && r.1 == x1 && r.3 == y)
                    {
                        let mut r = open.remove(pos);
                        r.3 = y + 1;
                        next_open.push(r);
                    } else {
                        next_open.push((x0, x1, y, y + 1));
                    }
                }
                rects.append(&mut open);
                open = next_open;
            }
            rects.append(&mut open);
            for (x0, x1, y0, y1) in rects {
                let part = CreateRectRgn(
                    (x0 as f32 * sx).floor() as i32,
                    (y0 as f32 * sy).floor() as i32,
                    (x1 as f32 * sx).ceil() as i32,
                    (y1 as f32 * sy).ceil() as i32,
                );
                CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
                let _ = DeleteObject(HGDIOBJ(part.0));
            }
            // The system owns the region after this call.
            SetWindowRgn(hwnd(h), Some(region), true);
        }
    }

    pub fn clear_window_region(h: Handle) {
        unsafe { SetWindowRgn(hwnd(h), None, true) };
    }

    /// Clips the window (drawing and hit-testing) to the union of the given
    /// rectangles, in window pixels.
    pub fn set_window_region_rects(h: Handle, rects: &[Rect]) {
        unsafe {
            let region = CreateRectRgn(0, 0, 0, 0);
            for r in rects {
                let part = CreateRectRgn(r.x, r.y, r.x + r.w, r.y + r.h);
                CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
                let _ = DeleteObject(HGDIOBJ(part.0));
            }
            SetWindowRgn(hwnd(h), Some(region), true);
        }
    }

    /// Prepares the chat window: a plain `WS_POPUP` (no frame, no caption) that
    /// can take keyboard focus and has its own taskbar button. `WS_SYSMENU` +
    /// `WS_MINIMIZEBOX` (no maximize box) give the taskbar's Minimize/Restore and
    /// Close; DWM's open/close animations are off so it appears in place.
    pub fn prepare_chat_window(h: Handle) {
        use windows::Win32::Graphics::Dwm::{
            DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU,
        };
        use windows::core::BOOL;
        unsafe {
            let style = GetWindowLongPtrW(hwnd(h), GWL_STYLE);
            let style = (style & !((WS_CAPTION.0 | WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0) as isize))
                | (WS_POPUP.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0) as isize;
            SetWindowLongPtrW(hwnd(h), GWL_STYLE, style);
            let ex = GetWindowLongPtrW(hwnd(h), GWL_EXSTYLE);
            let ex = (ex & !(WS_EX_TOOLWINDOW.0 as isize)) | WS_EX_APPWINDOW.0 as isize;
            SetWindowLongPtrW(hwnd(h), GWL_EXSTYLE, ex);
            let disable = BOOL(1);
            let _ = DwmSetWindowAttribute(
                hwnd(h),
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &disable as *const _ as *const _,
                std::mem::size_of::<BOOL>() as u32,
            );
            SetWindowPos(
                hwnd(h),
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            )
            .ok();
        }
    }

    /// Shows a window and gives it keyboard focus. The user just clicked the pet,
    /// so Windows normally lets us take the foreground; if it refuses (focus
    /// stealing protection), briefly attach to the foreground thread's input.
    pub fn show_and_activate(h: Handle) {
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::WindowsAndMessaging::{
            BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SW_SHOW,
            SetForegroundWindow, ShowWindow,
        };
        unsafe {
            let _ = ShowWindow(hwnd(h), SW_SHOW);
            if SetForegroundWindow(hwnd(h)).as_bool() {
                return;
            }
            let fg = GetForegroundWindow();
            let fg_thread = GetWindowThreadProcessId(fg, None);
            let me = GetCurrentThreadId();
            if fg_thread != 0 && fg_thread != me {
                let _ = AttachThreadInput(me, fg_thread, true);
                let _ = BringWindowToTop(hwnd(h));
                let _ = SetForegroundWindow(hwnd(h));
                let _ = AttachThreadInput(me, fg_thread, false);
            }
        }
    }

    /// The system double-click interval.
    pub fn double_click_time() -> std::time::Duration {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
        std::time::Duration::from_millis(unsafe { GetDoubleClickTime() } as u64)
    }

    pub fn is_minimized(h: Handle) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::IsIconic;
        unsafe { IsIconic(hwnd(h)).as_bool() }
    }

    pub fn minimize(h: Handle) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_MINIMIZE, ShowWindow};
        unsafe {
            let _ = ShowWindow(hwnd(h), SW_MINIMIZE);
        }
    }

    /// Restores a minimized window and brings it to the front.
    pub fn restore(h: Handle) {
        use windows::Win32::UI::WindowsAndMessaging::{SW_RESTORE, ShowWindow};
        unsafe {
            let _ = ShowWindow(hwnd(h), SW_RESTORE);
        }
        show_and_activate(h);
    }

    /// Sets the window's taskbar / Alt+Tab icon from straight RGBA pixels.
    pub fn set_window_icon(h: Handle, rgba: &[u8], w: u32, hgt: u32) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateIcon, ICON_BIG, ICON_SMALL, SendMessageW, WM_SETICON,
        };
        let bgra: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[2], p[1], p[0], p[3]])
            .collect();
        // Opaque AND mask (all zero): the alpha channel does the masking.
        let row = (w as usize).div_ceil(32) * 4;
        let and = vec![0u8; row * hgt as usize];
        unsafe {
            if let Ok(icon) = CreateIcon(
                None,
                w as i32,
                hgt as i32,
                1,
                32,
                and.as_ptr(),
                bgra.as_ptr(),
            ) {
                for kind in [ICON_SMALL, ICON_BIG] {
                    SendMessageW(
                        hwnd(h),
                        WM_SETICON,
                        Some(WPARAM(kind as usize)),
                        Some(LPARAM(icon.0 as isize)),
                    );
                }
            }
        }
    }

    thread_local! {
        static DARK_FRAMES: std::cell::RefCell<std::collections::HashMap<Handle, bool>> =
            Default::default();
    }

    /// Dark or light title bar / frame (only matters for windows with a caption).
    pub fn set_dark_frame(h: Handle, dark: bool) {
        use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
        use windows::core::BOOL;
        let changed = DARK_FRAMES.with(|m| m.borrow_mut().insert(h, dark) != Some(dark));
        if !changed {
            return;
        }
        let v = BOOL(dark as i32);
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd(h),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &v as *const _ as *const _,
                std::mem::size_of::<BOOL>() as u32,
            );
        }
    }

    /// Whether "Animation effects" is on in Windows settings (reduced motion off).
    pub fn animations_enabled() -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        };
        let mut on = windows::core::BOOL(1);
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(&mut on as *mut _ as *mut _),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
        }
        on.as_bool()
    }

    /// Windows display language, e.g. `"es-AR"`.
    pub fn system_ui_language() -> Option<String> {
        unsafe {
            let lang = GetUserDefaultUILanguage();
            let mut buf = [0u16; 85];
            let len = LCIDToLocaleName(lang as u32, Some(&mut buf), 0);
            (len > 1).then(|| String::from_utf16_lossy(&buf[..len as usize - 1]))
        }
    }

    pub fn open_path_blocking(path: &std::path::Path) -> Result<(), String> {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_NO_ASSOCIATION};
        use windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        };
        use windows::Win32::UI::Shell::{
            OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
            SHELLEXECUTEINFOW, SHOpenWithDialog, ShellExecuteExW,
        };
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let file = PCWSTR(file.as_ptr());
        // SAFETY: `file` lives until the end, and COM is only closed if it opened.
        let result = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            let mut info = SHELLEXECUTEINFOW {
                cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                lpFile: file,
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            let mut result = ShellExecuteExW(&mut info);
            if matches!(&result, Err(e) if e.code() == ERROR_NO_ASSOCIATION.to_hresult()) {
                let ask = OPENASINFO {
                    pcszFile: file,
                    pcszClass: PCWSTR::null(),
                    oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
                };
                result = SHOpenWithDialog(None, &ask);
            }
            if com.is_ok() {
                CoUninitialize();
            }
            result
        };
        match result {
            Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => Err(e.message()),
            _ => Ok(()),
        }
    }

    /// Returns false when another Botcito is already running in this session.
    pub fn acquire_single_instance() -> bool {
        use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
        use windows::Win32::System::Threading::CreateMutexW;
        unsafe {
            // The handle is intentionally leaked: it must live as long as the process.
            match CreateMutexW(None, true, w!(r"Local\BotcitoSingleInstance")) {
                Ok(_) => GetLastError() != ERROR_ALREADY_EXISTS,
                Err(_) => true,
            }
        }
    }

    fn autostart_command() -> Option<String> {
        let exe = std::env::current_exe().ok()?;
        Some(format!("\"{}\"", exe.display()))
    }

    pub fn set_autostart(enabled: bool) {
        unsafe {
            if enabled {
                let Some(cmd) = autostart_command() else {
                    return;
                };
                let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                let _ = RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    RUN_KEY,
                    RUN_VALUE,
                    REG_SZ.0,
                    Some(wide.as_ptr() as *const _),
                    (wide.len() * 2) as u32,
                );
            } else {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::Rect;
    use crate::pet::Run;

    pub type Handle = isize;

    pub fn handle_of(_window: &gpui::Window) -> Option<Handle> {
        None
    }
    pub fn prepare_pet_window(_h: Handle) {}
    pub fn window_rect(_h: Handle) -> Rect {
        Rect {
            x: 0,
            y: 0,
            w: 0,
            h: 0,
        }
    }
    pub fn move_window(_h: Handle, _x: i32, _y: i32) {}
    pub fn set_window_rect(_h: Handle, _r: Rect) {}
    pub fn set_topmost(_h: Handle, _topmost: bool) {}
    pub fn cursor_pos() -> (i32, i32) {
        (0, 0)
    }
    pub fn primary_button_down() -> bool {
        false
    }
    pub fn monitors() -> crate::monitors::Layout {
        crate::monitors::Layout::fallback()
    }
    pub fn set_visible(_h: Handle, _visible: bool) {}
    pub fn make_click_through(_h: Handle) {}
    pub fn set_click_through(_h: Handle, _through: bool) {}
    pub fn modifiers_down() -> crate::config::Modifiers {
        crate::config::Modifiers::default()
    }
    pub fn show_menu(_menu: &tray_icon::menu::Menu, _h: Handle) {}
    pub fn set_window_region(_h: Handle, _runs: &[Run], _sx: f32, _sy: f32) {}
    pub fn clear_window_region(_h: Handle) {}
    pub fn set_window_region_rects(_h: Handle, _rects: &[Rect]) {}
    pub fn prepare_chat_window(_h: Handle) {}
    pub fn show_and_activate(_h: Handle) {}
    pub fn animations_enabled() -> bool {
        true
    }
    pub fn is_minimized(_h: Handle) -> bool {
        false
    }
    pub fn minimize(_h: Handle) {}
    pub fn restore(_h: Handle) {}
    pub fn set_window_icon(_h: Handle, _rgba: &[u8], _w: u32, _hgt: u32) {}
    pub fn set_dark_frame(_h: Handle, _dark: bool) {}
    pub fn double_click_time() -> std::time::Duration {
        std::time::Duration::from_millis(400)
    }
    pub fn system_ui_language() -> Option<String> {
        std::env::var("LANG").ok()
    }
    pub fn open_path_blocking(_path: &std::path::Path) -> Result<(), String> {
        Err("not supported".into())
    }
    pub fn set_autostart(_enabled: bool) {}
    pub fn acquire_single_instance() -> bool {
        true
    }
}
