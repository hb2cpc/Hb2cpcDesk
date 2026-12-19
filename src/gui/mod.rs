//! The personal build's windows, drawn with GPUI: the main window, the incoming-connection
//! window, and the remote desktop, file-transfer and tunnel windows.

mod cm;
#[cfg(windows)]
mod cursor_win;
mod dialogs;
mod file_transfer;
mod home;
#[cfg(windows)]
mod installer;
mod main_window;
mod peers;
mod port_forward;
mod remote;
mod session;
mod settings;
mod smooth_scroll;

pub use cm::run_cm_window;
#[cfg(windows)]
pub use installer::run_installer_window;
pub(crate) use session::GpuiSession;
pub use session::run_session_window;

use hbb_common::config::LocalConfig;
use ui_gpui::gpui_kit::{
    self,
    component::{theme::Theme, ThemeMode},
    *,
};

pub(crate) const APP_NAME: &str = crate::personal::APP_TITLE;
const WINDOW_OPTION: &str = "personal-gpui-window";
pub(crate) const ICON_PNG: &[u8] = include_bytes!("../../res/personal/icon.png");

pub fn run_main_window() {
    std::thread::spawn(crate::ui_interface::check_zombie);
    crate::common::check_software_update();
    #[cfg(target_os = "linux")]
    std::thread::spawn(crate::ipc::start_pa);
    #[cfg(windows)]
    {
        crate::platform::windows::start_personal_portable_tray();
        crate::platform::windows::sync_personal_autostart();
    }
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            let open = |cx: &mut App| {
                let options = window_options(cx);
                gpui_kit::open_window(options, cx, |window, cx| {
                    main_window::MainWindow::new(window, cx)
                })
            };
            let mut opening = open(cx);
            // Without a window the tray icon and a second launch would do nothing. This process may
            // also run the server, so it keeps trying instead of quitting.
            cx.spawn(async move |cx| {
                while let Err(err) = opening.await {
                    hbb_common::throttled_log!(
                        std::time::Duration::from_secs(60),
                        error,
                        "Could not open the main window: {err}"
                    );
                    cx.background_executor().timer(std::time::Duration::from_secs(5)).await;
                    opening = cx.update(open);
                }
            })
            .detach();
        });
}

/// Ends a process whose only window could not be opened, so that it does not linger unseen.
pub(crate) fn quit_unless_opened<T: 'static>(opening: Task<Result<T>>, tell_user: bool, cx: &mut App) {
    cx.spawn(async move |cx| {
        if let Err(err) = opening.await {
            hbb_common::log::error!("Could not open the window: {err}");
            #[cfg(windows)]
            if tell_user {
                crate::platform::windows::show_personal_error(&format!("窗口没有打开：{err}"));
            }
            #[cfg(not(windows))]
            let _ = tell_user;
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

fn window_options(cx: &mut App) -> WindowOptions {
    let size = size(px(756.), px(454.));
    let saved: Vec<f32> = LocalConfig::get_option(WINDOW_OPTION)
        .split(',')
        .filter_map(|v| v.parse().ok())
        .collect();
    // Closing saves the size even if it was never changed, so the former 880x560 default would
    // otherwise stick on computers that already ran the app.
    let old_default = |w: f32, h: f32| (w - 880.).abs() < 1. && (h - 560.).abs() < 1.;
    let bounds = match saved[..] {
        [_, _, w, h, maximized] if maximized == 0. && old_default(w, h) => {
            WindowBounds::centered(None, size, cx)
        }
        [x, y, w, h, maximized] if w >= 640. && h >= 420. => {
            let bounds = Bounds::new(point(px(x), px(y)), gpui::size(px(w), px(h)));
            if maximized > 0. {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Windowed(bounds)
            }
        }
        _ => WindowBounds::centered(None, size, cx),
    };
    #[cfg(windows)]
    let (bounds, display_id) = match display_of(bounds.get_bounds(), cx) {
        Some(display) => (bounds, Some(display)),
        None => (WindowBounds::centered(None, size, cx), None),
    };
    #[cfg(not(windows))]
    let display_id = None;
    #[cfg(windows)]
    let show = !crate::platform::windows::is_personal_autostart_launch();
    #[cfg(not(windows))]
    let show = true;
    WindowOptions {
        window_bounds: Some(bounds),
        display_id,
        window_min_size: Some(gpui::size(px(640.), px(420.))),
        show,
        focus: show,
        app_id: Some(APP_NAME.to_owned()),
        ..component::TitleBar::window_options()
    }
}

/// The display to reopen the window on, or `None` to open it at the default size. GPUI looks at the
/// primary display only unless it is told another one, and replaces bounds that are not on it with
/// `fallback`, nearly the whole screen. Earlier versions saved that size, so it does not count.
#[cfg(windows)]
pub(crate) fn display_of(saved: Bounds<Pixels>, cx: &App) -> Option<DisplayId> {
    let displays = cx.displays();
    let areas: Vec<_> = displays.iter().map(|display| display.bounds()).collect();
    let fallback = cx.primary_display().map(|display| display.default_bounds().size);
    saved_display(saved, &areas, fallback).map(|index| displays[index].id())
}

#[cfg(windows)]
fn saved_display(
    saved: Bounds<Pixels>,
    displays: &[Bounds<Pixels>],
    fallback: Option<Size<Pixels>>,
) -> Option<usize> {
    let same = |a: Pixels, b: Pixels| (f32::from(a) - f32::from(b)).abs() < 1.;
    if fallback.is_some_and(|size| {
        same(saved.size.width, size.width) && same(saved.size.height, size.height)
    }) {
        return None;
    }
    displays.iter().position(|display| display.contains(&saved.center()))
}

pub(crate) fn save_window_bounds(window: &Window) {
    let (bounds, maximized) = match window.window_bounds() {
        WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => (b, 1),
        WindowBounds::Windowed(b) => (b, 0),
    };
    let value = format!(
        "{},{},{},{},{maximized}",
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
        f32::from(bounds.size.width),
        f32::from(bounds.size.height)
    );
    if LocalConfig::get_option(WINDOW_OPTION) != value {
        LocalConfig::set_option(WINDOW_OPTION.to_owned(), value);
    }
}

// The tray, a second launch and the close button find the window through this hook.
#[cfg(windows)]
pub(crate) fn attach_native_window(window: &Window) {
    use ui_gpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(handle) = HasWindowHandle::window_handle(window) {
        if let RawWindowHandle::Win32(handle) = handle.as_raw() {
            let hwnd = handle.hwnd.get() as _;
            crate::platform::windows::attach_personal_lite_window(hwnd);
            crate::platform::try_set_window_foreground(hwnd);
        }
    }
}

#[cfg(windows)]
pub(crate) fn native_window(window: &Window) -> Option<winapi::shared::windef::HWND> {
    use ui_gpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as _),
        _ => None,
    }
}

/// GPUI can minimize a window but not hide it; closing such a window only hides it.
pub(crate) fn hide_window(window: &mut Window) {
    #[cfg(windows)]
    if let Some(hwnd) = native_window(window) {
        unsafe { winapi::um::winuser::ShowWindow(hwnd, winapi::um::winuser::SW_HIDE) };
        return;
    }
    window.minimize_window();
}

pub(crate) fn show_window(window: &mut Window) {
    #[cfg(windows)]
    if let Some(hwnd) = native_window(window) {
        use winapi::um::winuser::{IsWindowVisible, ShowWindow, SW_SHOW};
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                ShowWindow(hwnd, SW_SHOW);
            }
        }
    }
    let _ = window;
}

/// Brings a window hidden in the tray back on screen without taking the focus.
pub(crate) fn reveal_window(window: &Window) {
    #[cfg(windows)]
    if let Some(hwnd) = native_window(window) {
        use winapi::um::winuser::{IsWindowVisible, ShowWindow, SW_SHOWNA};
        unsafe {
            if IsWindowVisible(hwnd) == 0 {
                ShowWindow(hwnd, SW_SHOWNA);
            }
        }
    }
    let _ = window;
}

pub(crate) fn translate(text: &str) -> String {
    crate::lang::translate(text.to_owned())
}

/// Equal-width digits, so IDs, sizes and timers line up and don't shift as they change.
pub(crate) fn tabular_nums() -> FontFeatures {
    FontFeatures::new([(FontFeatureTag::expect_valid(*b"tnum"), 1)])
}

pub(crate) fn is_dark() -> bool {
    crate::personal::is_dark_theme()
}

pub(crate) fn apply_theme(dark: bool, window: Option<&mut Window>, cx: &mut App) {
    Theme::change(
        if dark { ThemeMode::Dark } else { ThemeMode::Light },
        window,
        cx,
    );
    let p = Palette::get(dark);
    // `update`, not `global_mut`: only it carries the edited colors into the component tokens.
    Theme::update(cx, |theme| {
        theme.font_size = px(16.);
        theme.radius = px(8.);
        theme.radius_lg = px(10.);
        theme.colors.primary = p.button;
        theme.colors.primary_foreground = white();
        theme.colors.button_primary_foreground = white();
        theme.colors.button_primary = p.button;
        theme.colors.button_primary_hover = p.button.opacity(0.88);
        theme.colors.button_primary_active = p.button.opacity(0.8);
        theme.colors.primary_hover = p.button.opacity(0.88);
        theme.colors.primary_active = p.button.opacity(0.8);
        theme.colors.ring = p.accent;
        theme.colors.background = p.bg;
        theme.colors.foreground = p.text;
        theme.colors.border = p.border;
        theme.colors.input = p.border;
        theme.colors.muted_foreground = p.light_text;
        theme.colors.accent = p.menu_hover;
        theme.colors.accent_foreground = p.text;
        theme.colors.popover = p.bg;
        theme.colors.popover_foreground = p.text;
        theme.colors.title_bar = p.bg;
        theme.colors.title_bar_border = p.border;
        theme.colors.switch = p.switch_off;
        theme.colors.switch_thumb = white();
        theme.colors.danger = p.danger;
        theme.colors.success = p.positive;
    });
}

/// Slate-tinted neutrals around one blue; text pairs keep at least 4.5:1 contrast.
#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub accent: Hsla,
    pub button: Hsla,
    pub gray_bg: Hsla,
    pub bg: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub light_text: Hsla,
    pub lighter_text: Hsla,
    pub placeholder: Hsla,
    pub menu_hover: Hsla,
    pub soft: Hsla,
    pub positive: Hsla,
    pub danger: Hsla,
    pub warning: Hsla,
    pub switch_off: Hsla,
}

impl Palette {
    pub fn get(dark: bool) -> Self {
        if dark {
            Self {
                accent: rgb(0x8ab4ff).into(),
                button: rgb(0x2f6be8).into(),
                gray_bg: rgb(0x15181d).into(),
                // Matches the native caption colour `set_personal_title_bar` paints.
                bg: rgb(0x1d2128).into(),
                border: rgb(0x2e343e).into(),
                text: rgb(0xf1f5f9).into(),
                light_text: rgb(0xcbd5e1).into(),
                lighter_text: rgb(0xa3aebd).into(),
                placeholder: rgb(0x98a3b3).into(),
                menu_hover: rgb(0x303742).into(),
                soft: rgb(0x252a32).into(),
                positive: rgb(0x67bc94).into(),
                danger: rgb(0xf38c8c).into(),
                warning: rgb(0xd09a4e).into(),
                switch_off: rgb(0x4a5260).into(),
            }
        } else {
            Self {
                accent: rgb(0x1d4ed8).into(),
                button: rgb(0x2563eb).into(),
                gray_bg: rgb(0xf3f5f8).into(),
                bg: rgb(0xffffff).into(),
                border: rgb(0xe2e8f0).into(),
                text: rgb(0x0f172a).into(),
                light_text: rgb(0x475569).into(),
                lighter_text: rgb(0x5a6578).into(),
                placeholder: rgb(0x677284).into(),
                menu_hover: rgb(0xebeff4).into(),
                soft: rgb(0xf5f7fa).into(),
                positive: rgb(0x24835e).into(),
                danger: rgb(0xb33d40).into(),
                warning: rgb(0xb27b2f).into(),
                switch_off: rgb(0xcbd5e1).into(),
            }
        }
    }
}

/// A stroke icon drawn from a 24x24 SVG path, like `personal_icon` in src/ui/index.tis.
pub(crate) fn path_icon(d: &str) -> component::Icon {
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='black' \
         stroke-width='1.75' stroke-linecap='round' stroke-linejoin='round'><path d='{d}'/></svg>"
    );
    component::Icon::empty().data(svg.as_bytes())
}

pub(crate) mod icons {
    pub const BACK: &str = "M15 18l-6-6 6-6";
    pub const SETTINGS: &str = "M4 7h9M17 7h3M4 12h3M11 12h9M4 17h11M19 17h1M13 7a2 2 0 1 0 4 0a2 2 0 1 0-4 0M7 12a2 2 0 1 0 4 0a2 2 0 1 0-4 0M15 17a2 2 0 1 0 4 0a2 2 0 1 0-4 0";
    pub const COPY: &str = "M9 9h10v12H9zM5 15V3h10v2";
    pub const PASTE: &str = "M9 4h6v3H9zM9 5H6v16h12V5h-3";
    pub const EYE: &str = "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12zM9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0";
    pub const EYE_OFF: &str = "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12zM9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0M4 4l16 16";
    pub const CHECK: &str = "M5 12l5 5L20 7";
    pub const SEARCH: &str = "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6";
    pub const EMPTY: &str = "M5 4h14a2 2 0 0 1 2 2v10H3V6a2 2 0 0 1 2-2zM12 16v4M8 20h8";
    pub const REFRESH: &str = "M2.5 2v6h6M2.66 15.57a10 10 0 1 0 .57-8.38";
    pub const EDIT: &str = "M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4";
    pub const MORE: &str = "M12 5h.01M12 12h.01M12 19h.01";
    pub const CLOSE: &str = "M6 6l12 12M18 6L6 18";
    pub const FORWARD: &str = "M9 18l6-6-6-6";
    pub const UP: &str = "M12 19V5M5 12l7-7 7 7";
    pub const HOME: &str = "M3 11l9-7 9 7M5 10v10h5v-6h4v6h5V10";
    pub const FOLDER: &str = "M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z";
    pub const FOLDER_PLUS: &str = "M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM12 10v6M9 13h6";
    pub const FILE: &str = "M6 3h8l5 5v13H6zM14 3v5h5";
    pub const TRASH: &str = "M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3";
    pub const PLAY: &str = "M8 5v14l11-7z";
    pub const DISPLAY: &str = "M3 5h18v11H3zM8 20h8M12 16v4";
    pub const FOLDER_UP: &str = "M3 6h6l2 2h10v11H3zM12 11v5M9.5 13.5L12 11l2.5 2.5";
    pub const RECORD: &str = "M3 6h13v12H3zM16 10l5-3v10l-5-3";
    pub const BOLT: &str = "M13 3L5 14h6l-1 7 8-11h-6z";
    pub const KEYBOARD: &str = "M3 7h18v10H3zM7 10.5h.01M10.5 10.5h.01M14 10.5h.01M17 10.5h.01M8 14h8";
    pub const FULLSCREEN: &str = "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5";
    pub const SHIELD: &str = "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z";
}

/// RustDesk's dotted ID grouping: "123456789" -> "123 456 789".
pub(crate) fn format_id(id: &str) -> String {
    let id: String = id.chars().filter(|c| !c.is_whitespace()).collect();
    if id.len() <= 3 || !id.chars().all(|c| c.is_ascii_digit()) {
        return id;
    }
    let first = match id.len() % 3 {
        0 => 3,
        n => n,
    };
    let mut out = id[..first].to_owned();
    for chunk in id.as_bytes()[first..].chunks(3) {
        out.push(' ');
        out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
    }
    out
}

/// Reads what the device card copies ("ID: …" and a "…密码: …" line) as well as a bare ID
/// or address. Returns (id, password).
pub(crate) fn parse_connect_text(text: &str) -> (String, String) {
    let (mut id, mut pw) = (String::new(), String::new());
    for raw in text.lines() {
        let line = raw.trim();
        let Some(i) = line.find([':', '：']) else {
            continue;
        };
        let label = line[..i].trim().to_lowercase();
        let value = line[i..].trim_start_matches([':', '：']).trim();
        if label == "id" {
            id = value.to_owned();
        } else if label.contains("密码") || label.contains("password") {
            pw = value.to_owned();
        }
    }
    if id.is_empty() && pw.is_empty() {
        id = text.lines().next().unwrap_or_default().trim().to_owned();
    }
    (id.chars().filter(|c| !c.is_whitespace()).collect(), pw)
}

/// The colour a peer's platform badge gets: `string2RGB` in src/ui/common.tis.
pub(crate) fn badge_color(s: &str) -> Hsla {
    let mut hash: i32 = 5120;
    for c in s.encode_utf16() {
        hash = (c as i32).wrapping_add(hash.wrapping_shl(5).wrapping_sub(hash));
    }
    let i = hash % 16_777_216;
    let (r, g, b) = ((i >> 16) & 0xFF, (i >> 8) & 0x7F, i & 0xFF);
    let mut color: Hsla = rgb(((r << 16) | (g << 8) | b) as u32).into();
    color.a = 0.5;
    color
}

pub(crate) fn decode_data_url(url: &str) -> Option<Vec<u8>> {
    let (_, data) = url.split_once("base64,")?;
    crate::decode64(data).ok()
}

#[cfg(test)]
mod tests {
    // Not `use super::*`: GPUI's prelude has a `test` macro of its own.
    use super::{format_id, parse_connect_text};

    #[test]
    fn groups_numeric_ids_and_reads_copied_text() {
        assert_eq!(format_id("123456789"), "123 456 789");
        assert_eq!(format_id("1234"), "1 234");
        assert_eq!(format_id("host.lan:21118"), "host.lan:21118");
        assert_eq!(
            parse_connect_text("ID: 123 456 789\n一次性密码: abc123"),
            ("123456789".to_owned(), "abc123".to_owned())
        );
        assert_eq!(
            parse_connect_text("192.168.1.5:21118"),
            ("192.168.1.5:21118".to_owned(), String::new())
        );
    }

    #[test]
    #[cfg(windows)]
    fn the_main_window_reopens_on_its_display_or_at_the_default_size() {
        use super::{point, px, saved_display, size, Bounds};
        let bounds = |x, y, w, h| Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
        let (primary, second) = (bounds(0., 0., 1707., 1067.), bounds(1707., 0., 1707., 960.));
        let both = [primary, second];
        let fallback = Some(size(px(1536.), px(1067.)));
        assert_eq!(saved_display(bounds(300., 200., 756., 454.), &both, fallback), Some(0));
        assert_eq!(saved_display(bounds(2000., 200., 756., 454.), &both, fallback), Some(1));
        assert_eq!(saved_display(bounds(2000., 200., 756., 454.), &[primary], fallback), None);
        assert_eq!(saved_display(bounds(85.3, 0., 1536., 1066.7), &both, fallback), None);
    }
}
