use crate::{platform::windows, ui_cm_interface, ui_interface};
use base::config::keys;
use hbb_common::{config, log};
use std::ptr::{null, null_mut};
use winapi::{
    shared::{
        minwindef::{DWORD, LPARAM, LRESULT, WPARAM},
        windef::HWND,
    },
    um::{libloaderapi::GetModuleHandleW, winuser::*},
};

const MODE_ENV: &str = "RUSTDESK_PERSONAL_PE";
const CLASS: &str = "Hb2cpcDeskPersonalPE";
const ID_FIELD: u16 = 101;
const PASSWORD_FIELD: u16 = 102;
const STATUS_LABEL: u16 = 103;
const NEW_PASSWORD: u16 = 104;
const REFRESH: u16 = 105;
const SAVE: u16 = 106;
const QUIT: u16 = 107;

pub fn use_native_ui() -> bool {
    windows::is_winpe()
        || std::env::var_os(MODE_ENV).as_deref() == Some(std::ffi::OsStr::new("1"))
        || std::env::args_os().any(|arg| arg == "--pe")
}

pub(crate) fn init() {
    if !use_native_ui() {
        return;
    }
    std::env::set_var(MODE_ENV, "1");
    scrap::Display::force_gdi_capture();
    config::OVERWRITE_SETTINGS.write().unwrap().extend([
        (keys::OPTION_ENABLE_HWCODEC.to_owned(), "N".to_owned()),
        (
            keys::OPTION_ENABLE_DIRECTX_CAPTURE.to_owned(),
            "N".to_owned(),
        ),
        (keys::OPTION_ENABLE_AUDIO.to_owned(), "N".to_owned()),
        (
            keys::OPTION_ENABLE_REMOTE_RESTART.to_owned(),
            "N".to_owned(),
        ),
    ]);
}

pub fn start(args: &[String]) {
    if args.first().map(String::as_str) == Some("--cm") {
        return ui_cm_interface::start_ipc(ui_cm_interface::ConnectionManager {
            ui_handler: PeConnectionManager,
        });
    }
    if args
        .first()
        .is_some_and(|arg| !crate::common::is_empty_uni_link(arg))
    {
        return;
    }
    ui_interface::start_option_status_sync();
    if let Err(err) = show_host_window() {
        log::error!("Cannot start WinPE window: {err}");
    }
}

#[derive(Clone)]
struct PeConnectionManager;

impl ui_cm_interface::InvokeUiCM for PeConnectionManager {
    fn add_connection(&self, _client: &ui_cm_interface::Client) {}
    fn remove_connection(&self, _id: i32, _close: bool) {}
    fn new_message(&self, _id: i32, _text: String) {}
    fn change_theme(&self, _dark: String) {}
    fn change_language(&self) {}
    fn show_elevation(&self, _show: bool) {}
    fn update_voice_call_state(&self, _client: &ui_cm_interface::Client) {}
    fn file_transfer_log(&self, _action: &str, _log: &str) {}
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

const WIDTH: i32 = 440;
const HEIGHT: i32 = 330;
const LABEL: u16 = 0;
const DIVIDER: u16 = 108;

thread_local! {
    static DPI: std::cell::Cell<i32> = const { std::cell::Cell::new(96) };
    static FONTS: std::cell::Cell<[usize; 3]> = const { std::cell::Cell::new([0; 3]) };
    static ONLINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn px(value: i32) -> i32 {
    value * DPI.with(|dpi| dpi.get()) / 96
}

unsafe fn font(height: i32, bold: bool, face: &str) -> usize {
    use winapi::um::wingdi::*;
    CreateFontW(
        -px(height),
        0,
        0,
        0,
        if bold { FW_BOLD } else { FW_NORMAL },
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        DEFAULT_PITCH,
        wide(face).as_ptr(),
    ) as usize
}

fn show_host_window() -> std::io::Result<()> {
    unsafe {
        let class = wide(CLASS);
        let existing = FindWindowW(class.as_ptr(), null());
        if !existing.is_null() {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
            return Ok(());
        }
        let screen = GetDC(null_mut());
        if !screen.is_null() {
            let dpi = winapi::um::wingdi::GetDeviceCaps(screen, winapi::um::wingdi::LOGPIXELSY);
            ReleaseDC(null_mut(), screen);
            if dpi > 0 {
                DPI.with(|value| value.set(dpi));
            }
        }
        FONTS.with(|fonts| {
            fonts.set([
                font(12, false, "Microsoft YaHei UI"),
                font(24, true, "Segoe UI"),
                font(22, true, "Consolas"),
            ])
        });
        let module = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(window_proc);
        wc.hInstance = module;
        wc.hbrBackground = (COLOR_WINDOW + 1) as _;
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hIcon = LoadIconW(module, 1 as _);
        wc.lpszClassName = class.as_ptr();
        if RegisterClassW(&wc) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = winapi::shared::windef::RECT {
            left: 0,
            top: 0,
            right: px(WIDTH),
            bottom: px(HEIGHT),
        };
        AdjustWindowRectEx(&mut rect, style, 0, 0);
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(&format!("{} · 被控端", crate::personal::APP_TITLE)).as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            null_mut(),
            module,
            null_mut(),
        );
        if window.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        ShowWindow(window, SW_SHOW);
        let mut msg: MSG = std::mem::zeroed();
        loop {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err(std::io::Error::last_os_error()),
                0 => return Ok(()),
                _ => {
                    if IsDialogMessageW(window, &mut msg) == 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
    }
}

unsafe fn child(
    parent: HWND,
    class: &str,
    text: &str,
    id: u16,
    rect: [i32; 4],
    style: DWORD,
    font: usize,
) {
    let child = CreateWindowExW(
        0,
        wide(class).as_ptr(),
        wide(text).as_ptr(),
        WS_CHILD | WS_VISIBLE | style,
        px(rect[0]),
        px(rect[1]),
        px(rect[2]),
        px(rect[3]),
        parent,
        id as usize as _,
        GetModuleHandleW(null()),
        null_mut(),
    );
    if !child.is_null() {
        let fonts = FONTS.with(|fonts| fonts.get());
        SendMessageW(child, WM_SETFONT, fonts[font] as _, 1);
    }
}

unsafe fn set_text(window: HWND, id: u16, value: &str) {
    let field = GetDlgItem(window, id as _);
    let mut previous = [0u16; 256];
    let size = GetWindowTextW(field, previous.as_mut_ptr(), previous.len() as _);
    if previous[..size as usize]
        .iter()
        .copied()
        .eq(value.encode_utf16())
    {
        return;
    }
    SetWindowTextW(field, wide(value).as_ptr());
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            let readonly = ES_READONLY as u32 | ES_AUTOHSCROLL as u32;
            child(window, "STATIC", "本机 ID", LABEL, [24, 18, 200, 18], 0, 0);
            child(window, "EDIT", "", ID_FIELD, [24, 38, 392, 34], readonly, 1);
            child(window, "STATIC", "一次性密码", LABEL, [24, 82, 200, 18], 0, 0);
            child(window, "EDIT", "", PASSWORD_FIELD, [24, 102, 270, 32], readonly, 2);
            child(window, "BUTTON", "刷新密码", REFRESH, [316, 102, 100, 30], WS_TABSTOP, 0);
            child(window, "STATIC", "", DIVIDER, [24, 148, 392, 2], SS_ETCHEDHORZ, 0);
            child(window, "STATIC", "设置固定密码（至少 8 位）", LABEL, [24, 162, 270, 18], 0, 0);
            child(
                window,
                "EDIT",
                "",
                NEW_PASSWORD,
                [24, 183, 280, 28],
                ES_PASSWORD as u32 | ES_AUTOHSCROLL as u32 | WS_TABSTOP | WS_BORDER,
                0,
            );
            SendDlgItemMessageW(window, NEW_PASSWORD as _, u32::from(EM_SETLIMITTEXT), 64, 0);
            child(window, "BUTTON", "保存", SAVE, [316, 182, 100, 30], WS_TABSTOP, 0);
            child(window, "STATIC", "", STATUS_LABEL, [24, 230, 392, 20], 0, 0);
            child(
                window,
                "STATIC",
                "局域网内也可在控制端直接输入本机 IP 连接。",
                LABEL,
                [24, 252, 392, 20],
                0,
                0,
            );
            child(window, "BUTTON", "退出", QUIT, [316, 284, 100, 30], WS_TABSTOP, 0);
            SetTimer(window, 1, 750, None);
            SendMessageW(window, WM_TIMER, 1, 0);
        }
        WM_CTLCOLORSTATIC => {
            use winapi::um::wingdi::{SetBkMode, SetTextColor, RGB, TRANSPARENT};
            let dc = wparam as winapi::shared::windef::HDC;
            let color = match GetDlgCtrlID(lparam as HWND) as u16 {
                STATUS_LABEL if ONLINE.with(|online| online.get()) => RGB(0x1a, 0x7f, 0x37),
                STATUS_LABEL => RGB(0xb3, 0x59, 0x00),
                ID_FIELD | PASSWORD_FIELD => RGB(0x1b, 0x23, 0x30),
                _ => RGB(0x5a, 0x66, 0x77),
            };
            SetTextColor(dc, color);
            SetBkMode(dc, TRANSPARENT as _);
            return GetSysColorBrush(COLOR_WINDOW) as LRESULT;
        }
        WM_TIMER => {
            let status = ui_interface::get_connect_status();
            let password = ui_interface::temporary_password();
            set_text(window, ID_FIELD, &status.id);
            set_text(window, PASSWORD_FIELD, &password);
            let online = status.status_num > 0;
            ONLINE.with(|value| value.set(online));
            set_text(
                window,
                STATUS_LABEL,
                if online {
                    "● 已就绪，等待对方连接"
                } else {
                    "● 正在连接服务器…请确认 PE 网络已初始化"
                },
            );
        }
        WM_COMMAND => match wparam as u16 {
            REFRESH => {
                ui_interface::update_temporary_password();
                SendMessageW(window, WM_TIMER, 1, 0);
            }
            SAVE => {
                let mut text = [0u16; 65];
                let n = GetDlgItemTextW(
                    window,
                    NEW_PASSWORD as _,
                    text.as_mut_ptr(),
                    text.len() as _,
                );
                let password = String::from_utf16_lossy(&text[..n as usize]);
                text.fill(0);
                let (message, icon) = if password.chars().count() < 8 {
                    ("请输入至少 8 位的新密码。", MB_ICONWARNING)
                } else if ui_interface::set_permanent_password_with_result(password) {
                    set_text(window, NEW_PASSWORD, "");
                    ("固定密码已保存。", MB_ICONINFORMATION)
                } else {
                    ("没有保存密码，请确认被控服务已启动。", MB_ICONERROR)
                };
                MessageBoxW(
                    window,
                    wide(message).as_ptr(),
                    wide(crate::personal::APP_TITLE).as_ptr(),
                    MB_OK | icon,
                );
            }
            QUIT => {
                DestroyWindow(window);
            }
            _ => {}
        },
        WM_CLOSE => {
            if !FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()).is_null() {
                ShowWindow(window, SW_MINIMIZE);
            } else if MessageBoxW(
                window,
                wide("退出后对方将无法连接本机，确定退出？").as_ptr(),
                wide(crate::personal::APP_TITLE).as_ptr(),
                MB_OKCANCEL | MB_ICONQUESTION,
            ) == IDOK
            {
                DestroyWindow(window);
            }
        }
        WM_DESTROY => {
            KillTimer(window, 1);
            for handle in FONTS.with(|fonts| fonts.get()) {
                winapi::um::wingdi::DeleteObject(handle as _);
            }
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    0
}
