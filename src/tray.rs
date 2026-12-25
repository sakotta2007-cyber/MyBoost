//! Иконка MyBoost в системном трее и сворачивание окна в трей.
//!
//! Реализовано на Win32 API без дополнительных зависимостей: скрытое
//! message-only окно принимает сообщения от `Shell_NotifyIconW`, по клику
//! возвращает главное окно, а по правому клику показывает меню
//! «Открыть / Свернуть в трей / Выход».

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{mpsc, OnceLock};
use std::thread;
use std::time::Duration;

use eframe::egui;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW,
    PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
    TrackPopupMenu, TranslateMessage, UnregisterClassW,
    HWND_MESSAGE, IDI_APPLICATION, MF_SEPARATOR, MF_STRING, MSG, TPM_LEFTALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TPM_TOPALIGN, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY,
    WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
};

const WM_TRAYICON: u32 = WM_APP + 1;
const ICON_ICO: &[u8] = include_bytes!("../assets/myboost.ico");

static TRAY_CTX: OnceLock<egui::Context> = OnceLock::new();
static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

/// Владелец фонового потока трея. При удалении аккуратно закрывает окно трея
/// и убирает иконку из панели задач.
pub struct TrayHandle {
    hwnd: isize,
}

impl TrayHandle {
    pub fn spawn(ctx: egui::Context) -> Option<Self> {
        let _ = TRAY_CTX.set(ctx);
        let (tx, rx) = mpsc::channel::<isize>();
        thread::Builder::new()
            .name("myboost-tray".to_string())
            .spawn(move || tray_thread(tx))
            .ok()?;
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(hwnd) if hwnd != 0 => Some(Self { hwnd }),
            _ => None,
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        let hwnd = self.hwnd as HWND;
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Сворачивает главное окно в трей (скрывает его, оставляя иконку в трее).
pub fn minimize_to_tray(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    ctx.request_repaint();
}

fn restore_main_window() {
    if let Some(ctx) = TRAY_CTX.get() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
        // После скрытого logic-прохода окно уже показано; будим следующий
        // кадр, чтобы отрисовать актуальный интерфейс.
        ctx.request_repaint_after(Duration::from_millis(50));
    }
}

fn hide_main_window() {
    if let Some(ctx) = TRAY_CTX.get() {
        minimize_to_tray(ctx);
    }
}

fn exit_app() {
    if let Some(ctx) = TRAY_CTX.get() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        ctx.request_repaint();
    }
}

fn read_u16(bytes: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(off..off + 2)?.try_into().ok()?))
}

fn read_u32(bytes: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(off..off + 4)?.try_into().ok()?))
}

/// Достаёт из встроенного ICO PNG-данные иконки нужного размера и создаёт HICON.
fn load_tray_icon() -> (isize, bool) {
    if let Some((data, w, h)) = pick_icon_entry(ICON_ICO, 32) {
        let icon = unsafe {
            CreateIconFromResourceEx(
                data.as_ptr(),
                data.len() as u32,
                1,
                0x0003_0000,
                w as i32,
                h as i32,
                0,
            )
        };
        if !icon.is_null() {
            return (icon as isize, true);
        }
    }
    let fallback = unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) };
    (fallback as isize, false)
}

fn pick_icon_entry(ico: &[u8], preferred: u8) -> Option<(&[u8], u16, u16)> {
    if ico.len() < 6 || read_u16(ico, 2)? != 1 {
        return None;
    }
    let count = read_u16(ico, 4)? as usize;
    let mut first: Option<(&[u8], u16, u16)> = None;
    for i in 0..count {
        let off = 6 + i * 16;
        let width = *ico.get(off)?;
        let height = *ico.get(off + 1)?;
        let size = read_u32(ico, off + 8)? as usize;
        let image_off = read_u32(ico, off + 12)? as usize;
        let data = ico.get(image_off..image_off.checked_add(size)?)?;
        let w = if width == 0 { 256u16 } else { width as u16 };
        let h = if height == 0 { 256u16 } else { height as u16 };
        if first.is_none() {
            first = Some((data, w, h));
        }
        if width == preferred && height == preferred {
            return Some((data, w, h));
        }
    }
    first
}

fn make_nid(hwnd: HWND, icon: isize) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAYICON;
    nid.hIcon = icon as *mut c_void;
    let tip = wide("MyBoost");
    let n = tip.len().min(nid.szTip.len());
    nid.szTip[..n].copy_from_slice(&tip[..n]);
    nid
}

fn tray_thread(init_tx: mpsc::Sender<isize>) {
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    let hinstance = module as *mut c_void;
    let class_name = wide("MyBoostTrayWindow");
    let (icon, icon_owned) = load_tray_icon();

    let wc = WNDCLASSW {
        style: 0,
        lpfnWndProc: Some(tray_wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: icon as *mut c_void,
        hCursor: std::ptr::null_mut(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };
    let atom = unsafe { RegisterClassW(&wc) };
    if atom == 0 {
        let _ = init_tx.send(0);
        return;
    }

    let window_name = wide("MyBoostTrayWindow");
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            window_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        unsafe {
            UnregisterClassW(class_name.as_ptr(), hinstance);
        }
        let _ = init_tx.send(0);
        return;
    }

    TRAY_ICON.store(icon, Ordering::Relaxed);
    let taskbar_msg = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    TASKBAR_CREATED.store(taskbar_msg, Ordering::Relaxed);

    let nid = make_nid(hwnd, icon);
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
    let _ = init_tx.send(hwnd as isize);

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let nid = make_nid(hwnd, icon);
        Shell_NotifyIconW(NIM_DELETE, &nid);
        if icon_owned && !(icon as *mut c_void).is_null() {
            DestroyIcon(icon as *mut c_void);
        }
        UnregisterClassW(class_name.as_ptr(), hinstance);
    }
    TRAY_ICON.store(0, Ordering::Relaxed);
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let taskbar_msg = TASKBAR_CREATED.load(Ordering::Relaxed);
    if msg == WM_TRAYICON {
        let event = (lparam & 0xFFFF) as u32;
        match event {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => restore_main_window(),
            WM_RBUTTONUP | WM_CONTEXTMENU => show_tray_menu(hwnd),
            _ => {}
        }
        return 0;
    }
    if taskbar_msg != 0 && msg == taskbar_msg {
        let icon = TRAY_ICON.load(Ordering::Relaxed);
        if !hwnd.is_null() && icon != 0 {
            let nid = make_nid(hwnd, icon);
            Shell_NotifyIconW(NIM_ADD, &nid);
        }
        return 0;
    }
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let open = wide("Открыть MyBoost");
    let hide = wide("Свернуть в трей");
    let exit = wide("Выход");
    AppendMenuW(menu, MF_STRING, 1, open.as_ptr());
    AppendMenuW(menu, MF_STRING, 2, hide.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, 3, exit.as_ptr());

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_LEFTALIGN | TPM_TOPALIGN,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    );
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
    match cmd {
        1 => restore_main_window(),
        2 => hide_main_window(),
        3 => exit_app(),
        _ => {}
    }
}
