#![cfg(windows)]

use crate::httpctl;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GlobalFree, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateDIBSection, DeleteObject, GetSysColor, MonitorFromPoint, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, COLOR_MENUTEXT, DIB_RGB_COLORS, HBITMAP, HDC, MONITOR_DEFAULTTONULL,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory, IWICPalette,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    ExtractIconExW, SetCurrentProcessExplicitAppUserModelID, ShellExecuteW, Shell_NotifyIconW,
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_LARGE_ICON, NIIF_USER, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, NIN_SELECT, NOTIFYICONDATAW, NOTIFYICONDATAW_0,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, GetSystemMetrics, InsertMenuItemW, LoadCursorW, LoadIconW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow, TrackPopupMenu,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, HICON, HMENU, IDC_ARROW, IDI_APPLICATION,
    MENUITEMINFOW, MF_SEPARATOR, MIIM_BITMAP, MIIM_ID, MIIM_STRING, MSG, SM_CXSMICON,
    SW_SHOWNORMAL, TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU,
    WM_DESTROY, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSEXW, WS_OVERLAPPED,
};

const WM_TRAY: u32 = WM_APP + 1;
// windows 0.58 exports NIN_SELECT (WM_USER) but not NIN_KEYSELECT (WM_USER + 1).
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;
// TrackPopupMenu runs a nested loop, so a second tray click in the same gesture
// would open another menu and dismiss the first. One menu at a time.
static MENU_OPEN: AtomicBool = AtomicBool::new(false);
static INSTANCE_MUTEX: AtomicIsize = AtomicIsize::new(0);
const ID_OPEN_HOME: usize = 1001;
const ID_OPEN_ADMIN: usize = 1002;
const ID_OPEN_OVERLAY: usize = 1003;
const ID_OPEN_STAGE: usize = 1007;
const ID_COPY_OVERLAY: usize = 1008;
const ID_ABOUT: usize = 1004;
const ID_RESTART: usize = 1005;
const ID_QUIT: usize = 1006;

/// Port 42420 keeps the name the installed app already holds.
/// Any other port gets its own mutex so `just run` can sit beside it.
fn instance_mutex_name(port: &str) -> String {
    if port == "42420" {
        "Local\\JB2SingleInstance".into()
    } else {
        format!("Local\\JB2SingleInstance-{port}")
    }
}

fn listen_port_arg() -> String {
    let mut args = std::env::args();
    while let Some(a) = args.next() {
        if a == "-port" {
            if let Some(p) = args.next() {
                let p = p.trim();
                if !p.is_empty() {
                    return p.to_string();
                }
            }
        }
    }
    "42420".into()
}

fn create_instance_mutex() -> windows::core::Result<HANDLE> {
    let name = instance_mutex_name(&listen_port_arg());
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { CreateMutexW(None, true, PCWSTR(wide.as_ptr())) }
}

pub fn wait_for_quit() {
    unsafe {
        let mutex = create_instance_mutex();
        if windows::Win32::Foundation::GetLastError()
            == windows::Win32::Foundation::ERROR_ALREADY_EXISTS
        {
            crate::fatal("JB2 is already running");
        }
        if let Ok(h) = mutex {
            INSTANCE_MUTEX.store(h.0 as isize, Ordering::SeqCst);
        }

        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // Win10 turns the tray balloon into a toast only when the process has an AppUserModelID.
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("JB2"));
        let instance = GetModuleHandleW(None).expect("module");
        let icon = load_app_icon();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(tray_proc),
            hInstance: instance.into(),
            hIcon: icon,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("JB2Tray"),
            hIconSm: icon,
            ..Default::default()
        };
        RegisterClassExW(&class);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("JB2Tray"),
            w!("JB2"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            instance,
            None,
        )
        .expect("tray window");

        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: icon,
            Anonymous: NOTIFYICONDATAW_0::default(),
            ..Default::default()
        };
        copy_tip(&mut nid.szTip, "JB2");
        if !Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
            crate::fatal("failed to add tray icon");
        }
        // hBalloonIcon is ignored unless the icon speaks NOTIFYICON_VERSION_4.
        nid.Anonymous.uVersion = 4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
        open_on_start(&mut nid, icon);
        crate::ytplay::sig::boot(hwnd, &crate::httpctl::serving_url(""));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        httpctl::stop();
    }
}

unsafe extern "system" fn tray_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY => {
            // NOTIFYICON_VERSION_4 packs the event in the low word of lParam.
            // The high word is the icon id, so a full-value compare never matches.
            if tray_click(lparam.0) {
                show_menu(hwnd, tray_anchor(wparam.0, lparam.0));
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn show_menu(hwnd: HWND, anchor: Option<(i32, i32)>) {
    if MENU_OPEN.swap(true, Ordering::SeqCst) {
        return;
    }
    let _guard = MenuGuard;
    unsafe {
        let menu = CreatePopupMenu().expect("menu");
        let icons = menu_icons();
        let mut pos = 0u32;
        append_item(menu, &mut pos, ID_OPEN_HOME, "Home", icons.home);
        append_item(menu, &mut pos, ID_OPEN_ADMIN, "Control Panel", icons.admin);
        append_item(menu, &mut pos, ID_OPEN_STAGE, "Overlay Stage", icons.stage);
        append_item(menu, &mut pos, ID_OPEN_OVERLAY, "Overlay", icons.overlay);
        append_item(
            menu,
            &mut pos,
            ID_COPY_OVERLAY,
            "Copy Overlay URL",
            icons.copy,
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        pos += 1;
        append_item(menu, &mut pos, ID_ABOUT, "About", icons.about);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        pos += 1;
        append_item(menu, &mut pos, ID_RESTART, "Restart", icons.restart);
        append_item(menu, &mut pos, ID_QUIT, "Quit", icons.quit);
        let pt = menu_point(anchor);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = PostMessageW(hwnd, 0, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        icons.free();
        match cmd.0 as usize {
            ID_OPEN_HOME => open_url(&httpctl::serving_url("/")),
            ID_OPEN_ADMIN => open_url(&httpctl::serving_url("/admin/")),
            ID_OPEN_OVERLAY => open_url(&httpctl::serving_url("/overlay/")),
            ID_COPY_OVERLAY => copy_text(hwnd, &httpctl::serving_url("/overlay/")),
            ID_OPEN_STAGE => open_url(&httpctl::serving_url("/stage/")),
            ID_ABOUT => show_about(hwnd),
            ID_RESTART => relaunch(),
            ID_QUIT => PostQuitMessage(0),
            _ => {}
        }
    }
}

fn close_instance_mutex() {
    let raw = INSTANCE_MUTEX.swap(0, Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(raw as *mut core::ffi::c_void));
        }
    }
}

/// Stop the listener, drop the single-instance mutex, start a new process, then quit.
fn relaunch() {
    httpctl::stop();
    close_instance_mutex();
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            crate::alert(&format!("failed to restart: {e}"));
            let _ = httpctl::start();
            return;
        }
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    match std::process::Command::new(&exe).args(&args).spawn() {
        Ok(_) => unsafe { PostQuitMessage(0) },
        Err(e) => {
            crate::alert(&format!("failed to restart: {e}"));
            if let Ok(h) = create_instance_mutex() {
                INSTANCE_MUTEX.store(h.0 as isize, Ordering::SeqCst);
            }
            let _ = httpctl::start();
        }
    }
}

struct MenuGuard;

impl Drop for MenuGuard {
    fn drop(&mut self) {
        MENU_OPEN.store(false, Ordering::SeqCst);
    }
}

// NOTIFYICON_VERSION_4: the event is the low word. The high word is the icon id,
// so comparing the whole lParam to WM_LBUTTONUP never matches.
fn tray_click(lparam: isize) -> bool {
    matches!(
        (lparam as u32) & 0xFFFF,
        WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU | NIN_SELECT | NIN_KEYSELECT
    )
}

// Version 4 puts the signed anchor in wParam. Version 3 puts the icon id there
// and leaves the high word of lParam clear, so those clicks use the cursor.
fn tray_anchor(wparam: usize, lparam: isize) -> Option<(i32, i32)> {
    if (lparam as u32) >> 16 == 0 {
        return None;
    }
    let lp = wparam as u32;
    Some(((lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32))
}

fn menu_point(anchor: Option<(i32, i32)>) -> POINT {
    unsafe {
        if let Some((x, y)) = anchor {
            let pt = POINT { x, y };
            if !MonitorFromPoint(pt, MONITOR_DEFAULTTONULL).is_invalid() {
                return pt;
            }
        }
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        pt
    }
}

fn append_item(menu: HMENU, pos: &mut u32, id: usize, text: &str, bmp: HBITMAP) {
    let mut wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let info = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_ID | MIIM_STRING | MIIM_BITMAP,
        wID: id as u32,
        dwTypeData: PWSTR(wide.as_mut_ptr()),
        cch: (wide.len() - 1) as u32,
        hbmpItem: bmp,
        ..Default::default()
    };
    unsafe {
        let _ = InsertMenuItemW(menu, *pos, true, &info);
    }
    *pos += 1;
}

struct MenuIcons {
    home: HBITMAP,
    admin: HBITMAP,
    stage: HBITMAP,
    overlay: HBITMAP,
    copy: HBITMAP,
    about: HBITMAP,
    restart: HBITMAP,
    quit: HBITMAP,
}

impl MenuIcons {
    fn free(self) {
        for bmp in [
            self.home,
            self.admin,
            self.stage,
            self.overlay,
            self.copy,
            self.about,
            self.restart,
            self.quit,
        ] {
            if !bmp.is_invalid() {
                unsafe {
                    let _ = DeleteObject(bmp);
                }
            }
        }
    }
}

// Rebuild each popup so COLOR_MENUTEXT tracks the theme. DestroyMenu does not free hbmpItem.
fn menu_icons() -> MenuIcons {
    let factory = unsafe {
        CoCreateInstance::<_, IWICImagingFactory>(
            &CLSID_WICImagingFactory,
            None,
            CLSCTX_INPROC_SERVER,
        )
        .ok()
    };
    MenuIcons {
        home: png_menu_bmp(factory.as_ref(), include_bytes!("tray_icons/home.png")),
        admin: png_menu_bmp(factory.as_ref(), include_bytes!("tray_icons/settings.png")),
        stage: png_menu_bmp(factory.as_ref(), include_bytes!("tray_icons/artboard.png")),
        overlay: png_menu_bmp(factory.as_ref(), include_bytes!("tray_icons/device-tv.png")),
        copy: png_menu_bmp(factory.as_ref(), include_bytes!("tray_icons/copy.png")),
        about: png_menu_bmp(
            factory.as_ref(),
            include_bytes!("tray_icons/info-circle.png"),
        ),
        restart: png_menu_bmp(factory.as_ref(), include_bytes!("tray_icons/refresh.png")),
        quit: png_menu_bmp(factory.as_ref(), include_bytes!("tray_icons/x.png")),
    }
}

fn png_menu_bmp(factory: Option<&IWICImagingFactory>, png: &[u8]) -> HBITMAP {
    let Some(factory) = factory else {
        return HBITMAP::default();
    };
    unsafe { png_menu_bmp_inner(factory, png) }.unwrap_or_default()
}

unsafe fn png_menu_bmp_inner(
    factory: &IWICImagingFactory,
    png: &[u8],
) -> windows::core::Result<HBITMAP> {
    let stream = factory.CreateStream()?;
    stream.InitializeFromMemory(png)?;
    let decoder = factory.CreateDecoderFromStream(
        &stream,
        std::ptr::null(),
        WICDecodeMetadataCacheOnDemand,
    )?;
    let frame = decoder.GetFrame(0)?;
    let converter = factory.CreateFormatConverter()?;
    converter.Initialize(
        &frame,
        &GUID_WICPixelFormat32bppBGRA,
        WICBitmapDitherTypeNone,
        None::<&IWICPalette>,
        0.0,
        WICBitmapPaletteTypeCustom,
    )?;
    let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 64) as u32;
    let scaler = factory.CreateBitmapScaler()?;
    scaler.Initialize(&converter, size, size, WICBitmapInterpolationModeFant)?;
    let stride = size * 4;
    let mut pixels = vec![0u8; (stride * size) as usize];
    scaler.CopyPixels(std::ptr::null(), stride, &mut pixels)?;

    let color = GetSysColor(COLOR_MENUTEXT);
    let (tr, tg, tb) = (
        (color & 0xFF) as u8,
        ((color >> 8) & 0xFF) as u8,
        ((color >> 16) & 0xFF) as u8,
    );
    for px in pixels.chunks_exact_mut(4) {
        let a = px[3] as u16;
        px[0] = ((tb as u16 * a) / 255) as u8;
        px[1] = ((tg as u16 * a) / 255) as u8;
        px[2] = ((tr as u16 * a) / 255) as u8;
    }

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let hbmp = CreateDIBSection(
        HDC::default(),
        &bmi,
        DIB_RGB_COLORS,
        &mut bits,
        HANDLE::default(),
        0,
    )?;
    if !bits.is_null() {
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
    }
    Ok(hbmp)
}

fn load_app_icon() -> HICON {
    unsafe {
        if let Ok(exe) = std::env::current_exe() {
            let wide: Vec<u16> = exe
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let mut large = HICON::default();
            let mut small = HICON::default();
            let n = ExtractIconExW(
                PCWSTR(wide.as_ptr()),
                0,
                Some(&mut large),
                Some(&mut small),
                1,
            );
            if n > 0 && !large.is_invalid() {
                return large;
            }
            if !small.is_invalid() {
                return small;
            }
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

fn show_about(hwnd: HWND) {
    unsafe {
        use windows::core::HSTRING;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
        let body = format!("Jukeboks 2\nrunning\n{}", crate::version());
        let _ = MessageBoxW(
            hwnd,
            &HSTRING::from(body),
            &HSTRING::from("About"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn copy_text(hwnd: HWND, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * size_of::<u16>();
    unsafe {
        // Another process can hold the clipboard for a few ms.
        let mut opened = OpenClipboard(hwnd).is_ok();
        if !opened {
            for _ in 0..8 {
                std::thread::sleep(std::time::Duration::from_millis(10));
                if OpenClipboard(hwnd).is_ok() {
                    opened = true;
                    break;
                }
            }
        }
        if !opened {
            return;
        }
        let _ = EmptyClipboard();
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) else {
            let _ = CloseClipboard();
            return;
        };
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr.cast::<u16>(), wide.len());
        let _ = GlobalUnlock(hmem);
        // 13 = CF_UNICODETEXT
        if SetClipboardData(13, HANDLE(hmem.0)).is_err() {
            let _ = GlobalFree(hmem);
            let _ = CloseClipboard();
            return;
        }
        let _ = CloseClipboard();
    }
}

fn open_on_start(nid: &mut NOTIFYICONDATAW, icon: HICON) {
    // -quiet: this launch only. Settings stay as stored.
    if std::env::args().any(|a| a == "-quiet") {
        return;
    }
    let cfg = httpctl::stored_config();
    if cfg.open_home {
        open_url(&httpctl::serving_url("/"));
    }
    if cfg.open_admin {
        open_url(&httpctl::serving_url("/admin/"));
    }
    if cfg.open_stage {
        open_url(&httpctl::serving_url("/stage/"));
    }
    if cfg.open_overlay {
        open_url(&httpctl::serving_url("/overlay/"));
    }
    if cfg.tray_toast {
        show_running_toast(nid, icon);
    }
}

fn show_running_toast(nid: &mut NOTIFYICONDATAW, icon: HICON) {
    unsafe {
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
        nid.hBalloonIcon = icon;
        copy_tip(&mut nid.szInfoTitle, "JB2");
        copy_tip(
            &mut nid.szInfo,
            "JB2 is running in the system tray. This popup can be turned off in Settings.",
        );
        let _ = Shell_NotifyIconW(NIM_MODIFY, nid);
    }
}

fn open_url(url: &str) {
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn copy_tip(dst: &mut [u16], s: &str) {
    let v: Vec<u16> = s.encode_utf16().collect();
    let n = v.len().min(dst.len().saturating_sub(1));
    dst[..n].copy_from_slice(&v[..n]);
    dst[n] = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_port_keeps_the_installed_mutex_name() {
        assert_eq!(instance_mutex_name("42420"), "Local\\JB2SingleInstance");
        assert_eq!(
            instance_mutex_name("42421"),
            "Local\\JB2SingleInstance-42421"
        );
    }

    #[test]
    fn version4_click_is_the_low_word() {
        // Icon id 1 in the high word is what Shell_NotifyIcon actually delivers.
        let left = ((1u32 << 16) | WM_LBUTTONUP) as isize;
        let select = ((1u32 << 16) | NIN_SELECT) as isize;
        let key = ((1u32 << 16) | NIN_KEYSELECT) as isize;
        let menu = ((1u32 << 16) | WM_CONTEXTMENU) as isize;
        let right = ((1u32 << 16) | WM_RBUTTONUP) as isize;
        // NIN_BALLOONSHOW is WM_USER + 2. A toast must not open the menu.
        let balloon = ((1u32 << 16) | (NIN_SELECT + 2)) as isize;
        assert!(tray_click(left));
        assert!(tray_click(select));
        assert!(tray_click(key));
        assert!(tray_click(menu));
        assert!(tray_click(right));
        assert!(!tray_click(balloon));
    }

    #[test]
    fn version4_anchor_is_signed() {
        let y = (-20i16) as u16 as u32;
        let wparam = 100u32 | (y << 16);
        let v4 = ((1u32 << 16) | NIN_SELECT) as isize;
        assert_eq!(tray_anchor(wparam as usize, v4), Some((100, -20)));
        // Version 3: raw mouse message, no icon id in the high word.
        assert_eq!(tray_anchor(1, WM_LBUTTONUP as isize), None);
    }
}
