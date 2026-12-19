//! The remote desktop page (src/ui/remote.tis and the personal toolbar of src/ui/header.tis):
//! the peer's screen, mouse input, the keyboard grab, the toolbar menus and their prompts.

use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use ::base::message_proto::{CursorData, DisplayInfo};
use hbb_common::{config::LocalConfig, log};
use ui_gpui::{
    gpui_kit::{
        self,
        component::{
            button::{Button, ButtonVariants as _},
            checkbox::Checkbox,
            h_flex,
            input::{Input, InputState},
            menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
            slider::{Slider, SliderState},
            tooltip::Tooltip,
            v_flex, ActiveTheme as _, Icon, IconName, Sizable as _, TitleBar, WindowExt as _,
        },
        prelude::FluentBuilder as _,
        *,
    },
    image::{imageops, Frame, RgbaImage},
};

use super::{
    file_transfer::FileTransfer, format_id, icons, is_dark, path_icon, session::GpuiSession,
    translate, Palette,
};
use crate::{
    client::{FileManager, Interface},
    common::input::{
        MOUSE_BUTTON_BACK, MOUSE_BUTTON_FORWARD, MOUSE_BUTTON_LEFT, MOUSE_BUTTON_RIGHT,
        MOUSE_BUTTON_WHEEL, MOUSE_TYPE_DOWN, MOUSE_TYPE_MOVE, MOUSE_TYPE_UP, MOUSE_TYPE_WHEEL,
    },
};

const SIZE_OPTION: &str = "personal-gpui-remote-size";
const TOOLBAR_H: f32 = 34.;
const MAX_CURSOR_SIDE: f32 = 256.;

#[derive(Clone, Default)]
pub(crate) struct Peer {
    pub username: String,
    pub hostname: String,
    pub platform: String,
    pub version: String,
    pub displays: Vec<DisplayInfo>,
    pub current_display: i32,
    pub sas_enabled: bool,
    pub privacy_screen: bool,
    pub additions: serde_json::Map<String, serde_json::Value>,
}

#[derive(Default)]
pub(crate) struct Quality {
    pub speed: Option<String>,
    pub fps: Option<i32>,
    pub delay: Option<i32>,
    pub bitrate: Option<i32>,
    pub codec: Option<String>,
    pub chroma: Option<String>,
}

pub(crate) enum Diagnostic {
    Starting,
    Established {
        route: &'static str,
        secured: bool,
        direct: bool,
        transport: &'static str,
    },
    Failed(&'static str),
    Ended,
}

pub(crate) enum RemoteEvent {
    Frame,
    Display {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        cursor_embedded: bool,
        scale: f64,
    },
    CursorData(CursorData),
    CursorId(u64),
    CursorPosition(i32, i32),
    PeerInfo(Peer),
    Displays(Vec<DisplayInfo>),
    CurrentDisplay(i32),
    Permission(String, bool),
    PrivacyScreenChanged,
    Quality(Quality),
    ConnectionType {
        secured: bool,
        direct: bool,
        stream: String,
    },
    Diagnostic(Diagnostic),
    Message(String),
    RecordStatus(bool),
    Screenshot(String),
    WindowsSessions(Vec<(u32, String)>),
    Printer(i32, String),
}

#[derive(Clone, Copy)]
struct Display {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    cursor_embedded: bool,
    scale: f64,
}

#[derive(Clone, Copy)]
struct Layout {
    area: Bounds<Pixels>,
    rect: Bounds<Pixels>,
    /// Logical pixels per remote pixel.
    k: f32,
}

struct Perms {
    keyboard: bool,
    clipboard: bool,
    audio: bool,
    file: bool,
    restart: bool,
    recording: bool,
    privacy_screen: bool,
}

struct RemoteCursor {
    hotx: i32,
    hoty: i32,
    w: u32,
    h: u32,
    rgba: Vec<u8>,
    image: Arc<RenderImage>,
}

struct ChatLine {
    name: String,
    text: String,
    time: String,
}

#[derive(Default)]
struct DiagnosticReport {
    state: Option<&'static str>,
    route: Option<&'static str>,
    reason: Option<&'static str>,
    protocol: Option<&'static str>,
    secured: Option<&'static str>,
    failed: bool,
    metrics: [Option<String>; 5],
}

pub(crate) struct RemoteView {
    session: GpuiSession,
    frame: Option<Arc<RenderImage>>,
    display: Option<Display>,
    peer: Peer,
    perms: Perms,
    conn: Option<(bool, bool, String)>,
    quality: [String; 6],
    recording: bool,
    show_recording_button: bool,
    cursors: HashMap<u64, RemoteCursor>,
    cursor_id: Option<u64>,
    cursor_pos: Option<(i32, i32)>,
    /// The peer moved its cursor; the local pointer takes over after a clear move.
    remote_moved: bool,
    local_anchor: Point<Pixels>,
    layout: Rc<Cell<Option<Layout>>>,
    hovered: bool,
    entered: bool,
    buttons: i32,
    last_pos: Option<(i32, i32)>,
    wheel: (f32, f32),
    chat: Vec<ChatLine>,
    diagnostic: DiagnosticReport,
    toolbar_peek: bool,
    #[cfg(windows)]
    native_cursor: Option<(u64, u32)>,
    files: Option<(AnyWindowHandle, Entity<FileTransfer>)>,
    fitted: bool,
    restored: bool,
}

impl RemoteView {
    pub fn new(session: GpuiSession, window: &mut Window, cx: &mut Context<Self>) -> Self {
        #[cfg(windows)]
        if let Some(hwnd) = super::native_window(window) {
            super::cursor_win::attach(hwnd);
        }
        cx.observe_window_activation(window, |this, window, cx| this.sync_grab(window, cx))
            .detach();
        Self {
            show_recording_button: LocalConfig::get_option("hide-recording-button") != "Y",
            session,
            frame: None,
            display: None,
            peer: Peer::default(),
            perms: Perms {
                keyboard: true,
                clipboard: true,
                audio: true,
                file: true,
                restart: true,
                recording: true,
                privacy_screen: true,
            },
            conn: None,
            quality: Default::default(),
            recording: false,
            cursors: HashMap::new(),
            cursor_id: None,
            cursor_pos: None,
            remote_moved: false,
            local_anchor: Point::default(),
            layout: Rc::new(Cell::new(None)),
            hovered: false,
            entered: false,
            buttons: 0,
            last_pos: None,
            wheel: (0., 0.),
            chat: Vec::new(),
            diagnostic: DiagnosticReport::default(),
            toolbar_peek: false,
            #[cfg(windows)]
            native_cursor: None,
            files: None,
            fitted: false,
            restored: saved_bounds().is_some(),
        }
    }

    /// The window the session opens with: the last remote window's size, or a centered default
    /// that is fitted to the peer's screen once it is known.
    pub fn window_bounds(cx: &mut App) -> (WindowBounds, Option<DisplayId>) {
        let centered = WindowBounds::centered(None, size(px(960.), px(640.)), cx);
        let Some((bounds, maximized)) = saved_bounds() else {
            return (centered, None);
        };
        #[cfg(windows)]
        let (bounds, display) = match super::display_of(bounds, cx) {
            Some(display) => (bounds, Some(display)),
            None => (centered.get_bounds(), None),
        };
        #[cfg(not(windows))]
        let display = None;
        if maximized {
            (WindowBounds::Maximized(bounds), display)
        } else {
            (WindowBounds::Windowed(bounds), display)
        }
    }

    pub fn files_window(&self) -> Option<(AnyWindowHandle, Entity<FileTransfer>)> {
        self.files.clone()
    }

    pub fn handle(&mut self, event: RemoteEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            RemoteEvent::Frame => {
                if let Some(frame) = self.session.ui_handler.take_frame() {
                    if let Some(old) = self.frame.replace(frame) {
                        cx.drop_image(old, Some(window));
                    }
                    cx.notify();
                }
            }
            RemoteEvent::Display {
                x,
                y,
                w,
                h,
                cursor_embedded,
                scale,
            } => {
                self.display = Some(Display {
                    x,
                    y,
                    w,
                    h,
                    cursor_embedded,
                    scale: if scale <= 0. { 1. } else { scale },
                });
                if self.recording {
                    self.session.record_screen(true);
                }
                self.fit_window(window, cx);
                cx.notify();
            }
            RemoteEvent::CursorData(cd) => {
                self.add_cursor(cd);
                cx.notify();
            }
            RemoteEvent::CursorId(id) => {
                if self.cursors.contains_key(&id) {
                    self.cursor_id = Some(id);
                    cx.notify();
                }
            }
            RemoteEvent::CursorPosition(x, y) => {
                if self.cursor_id.is_some() {
                    self.cursor_pos = Some((x, y));
                    self.remote_moved = true;
                    self.local_anchor = window.mouse_position();
                    cx.notify();
                }
            }
            RemoteEvent::PeerInfo(peer) => {
                self.peer = peer;
                self.recording = self.session.is_recording();
                cx.notify();
            }
            RemoteEvent::Displays(displays) => {
                self.peer.displays = displays;
                cx.notify();
            }
            RemoteEvent::CurrentDisplay(i) => {
                self.peer.current_display = i;
                self.session.switch_display(i);
                cx.notify();
            }
            RemoteEvent::Permission(name, on) => {
                match name.as_str() {
                    "keyboard" => self.perms.keyboard = on,
                    "clipboard" => self.perms.clipboard = on,
                    "audio" => self.perms.audio = on,
                    "restart" => self.perms.restart = on,
                    "recording" => self.perms.recording = on,
                    "privacy_mode" => self.perms.privacy_screen = on,
                    "file" => {
                        self.perms.file = on;
                        if !on {
                            self.hide_files(cx);
                        }
                    }
                    _ => {}
                }
                self.sync_grab(window, cx);
                cx.notify();
            }
            RemoteEvent::PrivacyScreenChanged => cx.notify(),
            RemoteEvent::Quality(q) => self.update_quality(q, cx),
            RemoteEvent::ConnectionType {
                secured,
                direct,
                stream,
            } => {
                self.conn = Some((secured, direct, stream));
                cx.notify();
            }
            RemoteEvent::Diagnostic(d) => self.update_diagnostic(d),
            RemoteEvent::Message(text) => {
                self.chat.push(ChatLine {
                    name: self.peer.username.clone(),
                    text,
                    time: now(),
                });
                self.open_chat(window, cx);
            }
            RemoteEvent::RecordStatus(on) => {
                self.recording = on;
                cx.notify();
            }
            RemoteEvent::Screenshot(msg) => self.screenshot_done(msg, window, cx),
            RemoteEvent::WindowsSessions(sessions) => {
                let this = cx.weak_entity();
                cx.spawn_in(window, async move |_, cx| {
                    // A later login prompt would cover the choice otherwise.
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    this.update_in(cx, |this, window, cx| {
                        this.choose_windows_session(sessions, window, cx)
                    })
                    .ok();
                })
                .detach();
            }
            RemoteEvent::Printer(id, path) => self.choose_printer(id, path, window, cx),
        }
    }

    /// Remembers the window for the next remote window; ends any recording.
    pub fn closing(&mut self, window: &Window) {
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Maximized(b) | WindowBounds::Fullscreen(b) => (b, 1),
            WindowBounds::Windowed(b) => (b, 0),
        };
        if self.fitted || self.restored {
            LocalConfig::set_option(
                SIZE_OPTION.to_owned(),
                format!(
                    "{},{},{},{},{maximized}",
                    f32::from(bounds.origin.x),
                    f32::from(bounds.origin.y),
                    f32::from(bounds.size.width),
                    f32::from(bounds.size.height)
                ),
            );
        }
        if self.recording {
            self.session.record_screen(false);
        }
        if self.entered {
            self.entered = false;
            self.session.leave(self.session.get_keyboard_mode());
        }
    }

    /// `handler.adaptSize`: the first time the peer's screen size is known, a window that
    /// has no remembered size is fitted to it, or maximized when it does not fit.
    fn fit_window(&mut self, window: &mut Window, cx: &App) {
        if self.fitted || self.restored {
            return;
        }
        self.fitted = true;
        let (Some(d), Some(screen)) = (self.display, window.display(cx)) else {
            return;
        };
        let sf = window.scale_factor().max(0.1);
        let wanted = size(px(d.w as f32 / sf), px(d.h as f32 / sf + TOOLBAR_H));
        let room = screen.visible_bounds().size;
        if wanted.width >= room.width || wanted.height >= room.height {
            window.zoom_window();
        } else {
            window.resize(wanted);
        }
    }

    fn update_quality(&mut self, q: Quality, cx: &mut Context<Self>) {
        let set = |slot: &mut String, value: Option<String>| {
            if let Some(value) = value {
                *slot = value;
            }
        };
        set(&mut self.quality[0], q.speed.clone());
        set(&mut self.quality[1], q.fps.map(|v| v.to_string()));
        if let Some(delay) = q.delay {
            self.quality[2] = if self.quality[1] == "0" { "0".into() } else { delay.to_string() };
        }
        set(&mut self.quality[3], q.bitrate.map(|v| v.to_string()));
        set(&mut self.quality[4], q.codec.clone());
        set(&mut self.quality[5], q.chroma.clone());
        self.update_diagnostic_metrics(&q);
        if self.session.get_toggle_option("show-quality-monitor".into()) {
            cx.notify();
        }
    }

    fn add_cursor(&mut self, cd: CursorData) {
        let (w, h) = (cd.width.max(0) as u32, cd.height.max(0) as u32);
        let rgba: Vec<u8> = cd.colors.into();
        if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize {
            return;
        }
        let mut bgra = rgba.clone();
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        let Some(buffer) = RgbaImage::from_raw(w, h, bgra) else {
            return;
        };
        let image = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
        self.cursors.insert(
            cd.id,
            RemoteCursor {
                hotx: cd.hotx,
                hoty: cd.hoty,
                w,
                h,
                rgba,
                image,
            },
        );
        self.cursor_id = Some(cd.id);
        #[cfg(windows)]
        {
            self.native_cursor = None;
        }
    }

    /// Remote pixels to the cursor image's own pixels; a Linux (Wayland) peer reports its
    /// cursor at the display's scale.
    fn cursor_scale(&self, k: f32) -> f32 {
        let remote = self.display.map_or(1., |d| d.scale as f32);
        if self.peer.platform == "Linux" {
            k * remote
        } else {
            k
        }
    }

    #[cfg(windows)]
    fn apply_native_cursor(&mut self, window: &Window) {
        let (Some(id), Some(layout)) = (self.cursor_id, self.layout.get()) else {
            return;
        };
        let scale = (self.cursor_scale(layout.k) * window.scale_factor()).max(0.05);
        let key = (id, (scale * 100.).round() as u32);
        if self.native_cursor == Some(key) {
            return;
        }
        let Some(c) = self.cursors.get(&id) else {
            return;
        };
        let scale = scale.min(MAX_CURSOR_SIDE / c.w.max(c.h) as f32);
        let (w, h) = (
            ((c.w as f32 * scale).round() as u32).max(1),
            ((c.h as f32 * scale).round() as u32).max(1),
        );
        let (hotx, hoty) = (
            (c.hotx.max(0) as f32 * scale) as u32,
            (c.hoty.max(0) as f32 * scale) as u32,
        );
        if (w, h) == (c.w, c.h) {
            super::cursor_win::set_shape(&c.rgba, w, h, hotx, hoty);
        } else if let Some(source) = RgbaImage::from_raw(c.w, c.h, c.rgba.clone()) {
            let scaled = imageops::resize(&source, w, h, imageops::FilterType::Triangle);
            super::cursor_win::set_shape(scaled.as_raw(), w, h, hotx, hoty);
        }
        self.native_cursor = Some(key);
    }

    /// Keys go to the peer while the pointer is over its screen in an active window with no
    /// prompt open (`handler.enter` / `handler.leave`).
    fn sync_grab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let want = self.hovered
            && self.display.is_some()
            && self.perms.keyboard
            && window.is_window_active()
            && !window.has_active_dialog(cx);
        #[cfg(windows)]
        super::cursor_win::set_active(
            want && !self.display.is_some_and(|d| d.cursor_embedded) && !self.remote_moved,
        );
        if want == self.entered {
            return;
        }
        self.entered = want;
        let mode = self.session.get_keyboard_mode();
        if want {
            self.session.enter(mode);
        } else {
            self.session.leave(mode);
        }
    }

    fn to_remote(&self, pos: Point<Pixels>) -> Option<(i32, i32)> {
        let (layout, d) = (self.layout.get()?, self.display?);
        let x = (f32::from(pos.x - layout.rect.origin.x) / layout.k).floor() as i32;
        let y = (f32::from(pos.y - layout.rect.origin.y) / layout.k).floor() as i32;
        Some((x.clamp(0, d.w - 1) + d.x, y.clamp(0, d.h - 1) + d.y))
    }

    fn send_mouse(&self, mask: i32, x: i32, y: i32, m: &Modifiers) {
        self.session
            .send_mouse(mask, x, y, m.alt, m.control, m.shift, m.platform);
    }

    fn mouse_move(
        &mut self,
        e: &MouseMoveEvent,
        hovered: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.hovered != hovered {
            self.hovered = hovered;
            cx.notify();
        }
        if window.is_fullscreen() {
            let y = f32::from(e.position.y);
            if !self.toolbar_peek && y <= 2. {
                self.toolbar_peek = true;
                cx.notify();
            // An open toolbar menu reaches below the toolbar and would close with it.
            } else if self.toolbar_peek && hovered && y > TOOLBAR_H + 20. {
                self.toolbar_peek = false;
                cx.notify();
            }
        }
        self.sync_grab(window, cx);
        if !(hovered || self.buttons != 0) || !self.perms.keyboard {
            return;
        }
        if self.remote_moved {
            let d = e.position - self.local_anchor;
            if f32::from(d.x).abs() <= 12. && f32::from(d.y).abs() <= 12. {
                return;
            }
            self.remote_moved = false;
            self.sync_grab(window, cx);
            cx.notify();
        }
        if self.pans() {
            cx.notify();
        }
        let Some(pos) = self.to_remote(e.position) else {
            return;
        };
        if self.last_pos != Some(pos) {
            self.last_pos = Some(pos);
            self.send_mouse((self.buttons << 3) | MOUSE_TYPE_MOVE, pos.0, pos.1, &e.modifiers);
        }
    }

    fn pans(&self) -> bool {
        self.layout.get().is_some_and(|l| {
            l.rect.size.width > l.area.size.width || l.rect.size.height > l.area.size.height
        })
    }

    fn mouse_down(&mut self, e: &MouseDownEvent, hovered: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !hovered || !self.perms.keyboard || window.has_active_dialog(cx) {
            return;
        }
        let Some(bit) = button_bit(e.button) else {
            return;
        };
        if let Some(pos) = self.to_remote(e.position) {
            if self.last_pos != Some(pos) {
                self.last_pos = Some(pos);
                self.send_mouse((self.buttons << 3) | MOUSE_TYPE_MOVE, pos.0, pos.1, &e.modifiers);
            }
        }
        self.remote_moved = false;
        self.buttons |= bit;
        self.send_mouse((bit << 3) | MOUSE_TYPE_DOWN, 0, 0, &e.modifiers);
    }

    fn mouse_up(&mut self, e: &MouseUpEvent) {
        let Some(bit) = button_bit(e.button) else {
            return;
        };
        if self.buttons & bit == 0 {
            return;
        }
        self.buttons &= !bit;
        self.send_mouse((bit << 3) | MOUSE_TYPE_UP, 0, 0, &e.modifiers);
    }

    fn scroll(&mut self, e: &ScrollEvent, hovered: bool) {
        if !hovered || !self.perms.keyboard {
            return;
        }
        let (dx, dy) = match e.delta {
            ScrollDelta::Lines(p) | ScrollDelta::Pages(p) => (sign(p.x), sign(p.y)),
            ScrollDelta::Pixels(p) => {
                self.wheel.0 += f32::from(p.x) / 40.;
                self.wheel.1 += f32::from(p.y) / 40.;
                let step = (self.wheel.0.trunc(), self.wheel.1.trunc());
                self.wheel.0 -= step.0;
                self.wheel.1 -= step.1;
                step
            }
        };
        let (dx, dy) = if dx.abs() > dy.abs() { (dx as i32, 0) } else { (0, dy as i32) };
        if dx != 0 || dy != 0 {
            self.send_mouse(MOUSE_TYPE_WHEEL, dx, dy, &e.modifiers);
        }
    }

    fn view_style(&self) -> String {
        let style = self.session.get_view_style();
        if style.is_empty() {
            "original".into()
        } else {
            style
        }
    }

    // ----- actions -----

    fn open_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.perms.file {
            return;
        }
        let in_window = self
            .peer
            .additions
            .get("desktop_file_transfer")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !in_window {
            self.transfer_file();
            return;
        }
        if let Some((handle, _)) = &self.files {
            let shown = handle
                .update(cx, |_, window, _| {
                    super::show_window(window);
                    window.activate_window();
                })
                .is_ok();
            if shown {
                return;
            }
            self.files = None;
        }
        if self.entered {
            self.entered = false;
            self.session.leave(self.session.get_keyboard_mode());
        }
        let session = self.session.clone();
        let hidden = !session.get_option("remote_show_hidden".into()).is_empty();
        let title = format!("传文件 · {}", self.session.get_id());
        let display_id = window.display(cx).map(|display| display.id());
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(display_id, size(px(960.), px(640.)), cx)),
            display_id,
            window_min_size: Some(size(px(480.), px(320.))),
            app_id: Some(super::APP_NAME.to_owned()),
            ..TitleBar::window_options()
        };
        let task = gpui_kit::open_window(options, cx, move |window, cx| {
            super::apply_theme(is_dark(), Some(window), cx);
            window.set_window_title(&title);
            let files = cx.new(|cx| FileTransfer::new(session.clone(), window, cx));
            window.on_window_should_close(cx, |window, _| {
                // Closing only hides it; transfers and the job list live on with the session.
                super::hide_window(window);
                false
            });
            session.read_remote_dir(String::new(), hidden);
            cx.new(|_| DesktopFiles { title, files })
        });
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            match task.await {
                Ok((handle, root)) => {
                    let files = cx.update(|cx| root.read(cx).files.clone());
                    this.update(cx, |this, _| this.files = Some((handle, files))).ok();
                }
                Err(err) => log::error!("Could not open the file transfer window: {err}"),
            }
        })
        .detach();
    }

    fn hide_files(&mut self, cx: &mut Context<Self>) {
        if let Some((handle, _)) = &self.files {
            handle.update(cx, |_, window, _| super::hide_window(window)).ok();
        }
    }

    /// `transfer_file`: a separate file-transfer window that reuses this session's login.
    fn transfer_file(&self) {
        let id = self.session.get_id();
        #[cfg(all(windows, feature = "personal-lite"))]
        if let Err(err) = start_personal_file_transfer(&self.session, &id) {
            log::error!("Failed to spawn file transfer: {err}");
        }
        #[cfg(not(all(windows, feature = "personal-lite")))]
        if let Err(err) = crate::run_me(vec!["--file-transfer", &id, &self.session.password]) {
            log::error!("Failed to spawn file transfer: {err}");
        }
    }

    fn toggle_recording(&mut self, cx: &mut Context<Self>) {
        self.session.record_screen(!self.recording);
        cx.notify();
    }

    fn os_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.session.get_option("os-password".into());
        if saved.is_empty() {
            self.edit_os_password(true, window, cx);
        } else {
            self.session.input_os_password(saved, true);
        }
    }

    fn edit_os_password(&mut self, login: bool, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.session.get_option("os-password".into());
        let auto = self.session.get_option("auto-login".into()) != "";
        let input = cx.new(|cx| {
            let mut state = InputState::new(window, cx).masked(true);
            state.set_value(saved.clone(), window, cx);
            state
        });
        let auto_login = Rc::new(Cell::new(auto));
        let session = self.session.clone();
        let submit: Rc<dyn Fn(&mut App)> = {
            let (input, auto_login) = (input.clone(), auto_login.clone());
            Rc::new(move |cx| {
                let p = input.read(cx).value().trim().to_owned();
                let a = auto_login.get();
                if p != saved {
                    session.set_option("os-password".into(), p.clone());
                }
                if a != auto {
                    session.set_option("auto-login".into(), if a { "Y" } else { "" }.into());
                }
                if login && !p.is_empty() {
                    session.input_os_password(p, true);
                }
            })
        };
        let field = input.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let dialog = dialog.text_size(px(14.));
            let (ok, enter, auto_box) = (submit.clone(), submit.clone(), auto_login.clone());
            dialog
                .title(translate("OS Password"))
                .w(px(420.))
                .child(
                    v_flex()
                        .gap_3()
                        .py_2()
                        .child(Input::new(&field).mask_toggle())
                        .child(
                            Checkbox::new("auto-login")
                                .label(translate("Auto Login"))
                                .checked(auto_box.get())
                                .on_click(move |on, window, _| {
                                    auto_box.set(*on);
                                    window.refresh();
                                }),
                        ),
                )
                .footer(dialog_buttons(move |_, cx| ok(cx)))
                .on_ok(move |_, _, cx| {
                    enter(cx);
                    true
                })
        });
        input.update(cx, |state, cx| state.focus(window, cx));
    }

    fn confirm_restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = format!(
            "{} {}@{}({}) ?",
            translate("Are you sure you want to restart"),
            self.peer.username,
            self.peer.hostname,
            self.peer_label()
        );
        let session = self.session.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let dialog = dialog.text_size(px(14.));
            let (s1, s2) = (session.clone(), session.clone());
            dialog
                .title(translate("Restart remote device"))
                .w(px(440.))
                .child(div().py_2().child(text.clone()))
                .footer(dialog_buttons(move |_, _| s1.restart_remote_device()))
                .on_ok(move |_, _, _| {
                    s2.restart_remote_device();
                    true
                })
        });
    }

    /// `handle_custom_image_quality`.
    fn custom_quality(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bitrate = self
            .session
            .get_custom_image_quality()
            .first()
            .copied()
            .unwrap_or(50);
        let extended = Rc::new(Cell::new(bitrate > 100));
        let show_fps = version_at_least(&self.peer.version, "1.2.0");
        let fps = self
            .session
            .get_option("custom-fps".into())
            .parse::<i32>()
            .ok()
            .filter(|f| (5..=120).contains(f))
            .unwrap_or(30);
        let max = if extended.get() { 2000. } else { 100. };
        let bitrate_state = cx.new(|_| {
            SliderState::new()
                .min(10.)
                .max(max)
                .step(1.)
                .default_value(bitrate as f32)
        });
        let fps_state = cx.new(|_| {
            SliderState::new()
                .min(5.)
                .max(120.)
                .step(1.)
                .default_value(fps as f32)
        });
        let session = self.session.clone();
        let apply: Rc<dyn Fn(&mut App)> = {
            let (b, f) = (bitrate_state.clone(), fps_state.clone());
            Rc::new(move |cx| {
                let bitrate = b.read(cx).value().start().round() as i32;
                session.save_custom_image_quality(bitrate);
                if show_fps {
                    session.set_custom_fps(f.read(cx).value().start().round() as i32);
                }
            })
        };
        window.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.text_size(px(14.));
            let b = bitrate_state.read(cx).value().start().round() as i32;
            let f = fps_state.read(cx).value().start().round() as i32;
            let (ok, enter, more, state) =
                (apply.clone(), apply.clone(), extended.clone(), bitrate_state.clone());
            dialog
                .title(translate("Custom Image Quality"))
                .w(px(460.))
                .child(
                    v_flex()
                        .gap_4()
                        .py_2()
                        .child(
                            h_flex()
                                .gap_3()
                                .child(div().flex_1().child(Slider::new(&bitrate_state)))
                                .child(div().w(px(112.)).child(format!("{b}% Bitrate")))
                                .child(
                                    Checkbox::new("more-bitrate")
                                        .label("More")
                                        .checked(more.get())
                                        .on_click(move |on, window, cx| {
                                            more.set(*on);
                                            let max = if *on { 2000. } else { 100. };
                                            state.update(cx, |s, cx| {
                                                s.set_max(max, window, cx);
                                                if s.value().start() > max {
                                                    s.set_value(max, window, cx);
                                                }
                                            });
                                        }),
                                ),
                        )
                        .when(show_fps, |this| {
                            this.child(
                                h_flex()
                                    .gap_3()
                                    .child(div().flex_1().child(Slider::new(&fps_state)))
                                    .child(div().w(px(112.)).child(format!("{f} FPS"))),
                            )
                        }),
                )
                .footer(dialog_buttons(move |_, cx| ok(cx)))
                .on_ok(move |_, _, cx| {
                    enter(cx);
                    true
                })
        });
    }

    fn screenshot_done(&mut self, msg: String, window: &mut Window, cx: &mut Context<Self>) {
        if !msg.is_empty() {
            self.session
                .msgbox("custom-nocancel-nook-hasclose-error", "Take screenshot", &msg, "");
            return;
        }
        let session = self.session.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let dialog = dialog.text_size(px(14.));
            let save = session.clone();
            dialog
                .title(translate("Take screenshot"))
                .w(px(480.))
                .child(div().py_2().child(translate("screenshot-action-tip")))
                .footer(
                    h_flex()
                        .w_full()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("shot-save")
                                .outline()
                                .label(format!("{}...", translate("Save as")))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let session = save.clone();
                                    let dir = documents_dir();
                                    let rx = cx.prompt_for_new_path(&dir, Some("screenshot.png"));
                                    cx.spawn(async move |_| {
                                        if let Ok(Ok(Some(path))) = rx.await {
                                            let err = crate::client::screenshot::handle_screenshot(
                                                format!("0:{}", path.display()),
                                            );
                                            if !err.is_empty() {
                                                session.msgbox(
                                                    "custom-error-nocancel-nook-hasclose",
                                                    "Take screenshot",
                                                    &err,
                                                    "",
                                                );
                                            }
                                        }
                                    })
                                    .detach();
                                }),
                        )
                        .child({
                            let session = session.clone();
                            Button::new("shot-copy")
                                .outline()
                                .label(translate("Copy to clipboard"))
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let err = crate::client::screenshot::handle_screenshot("1".into());
                                    if !err.is_empty() {
                                        session.msgbox(
                                            "custom-error-nocancel-nook-hasclose",
                                            "Take screenshot",
                                            &err,
                                            "",
                                        );
                                    }
                                })
                        })
                        .child(
                            Button::new("shot-cancel")
                                .outline()
                                .label(translate("Cancel"))
                                .on_click(|_, window, cx| {
                                    window.close_dialog(cx);
                                    crate::client::screenshot::handle_screenshot("2".into());
                                }),
                        ),
                )
                .on_cancel(|_, _, _| {
                    crate::client::screenshot::handle_screenshot("2".into());
                    true
                })
        });
    }

    fn choose_windows_session(
        &mut self,
        sessions: Vec<(u32, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let dialog = dialog.text_size(px(14.));
            let mut list = v_flex().gap_2().py_2();
            for (i, (sid, name)) in sessions.iter().enumerate() {
                let (session, sid) = (session.clone(), *sid);
                list = list.child(
                    Button::new(("windows-session", i))
                        .outline()
                        .w_full()
                        .label(name.clone())
                        .on_click(move |_, window, cx| {
                            session.send_selected_session_id(sid.to_string());
                            window.close_dialog(cx);
                        }),
                );
            }
            dialog
                .title(translate("Multiple Windows sessions found"))
                .w(px(420.))
                .close_button(false)
                .overlay_closable(false)
                .child(list)
                .on_cancel(|_, _, _| false)
        });
    }

    fn choose_printer(&mut self, id: i32, path: String, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(windows)]
        let names = crate::platform::windows::get_printer_names().unwrap_or_default();
        #[cfg(not(windows))]
        let names: Vec<String> = Vec::new();
        let session = self.session.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            let dialog = dialog.text_size(px(14.));
            let mut list = v_flex()
                .gap_2()
                .py_2()
                .child(translate("print-incoming-job-confirm-tip"));
            for (i, name) in names.iter().enumerate() {
                let (session, path, name) = (session.clone(), path.clone(), name.clone());
                list = list.child(
                    Button::new(("printer", i))
                        .outline()
                        .w_full()
                        .label(name.clone())
                        .on_click(move |_, window, cx| {
                            session.printer_response(id, path.clone(), name.clone());
                            window.close_dialog(cx);
                        }),
                );
            }
            dialog
                .title(translate("Incoming Print Job"))
                .w(px(480.))
                .child(list)
        });
    }

    fn open_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if window.has_active_dialog(cx) {
            return;
        }
        let input = cx.new(|cx| InputState::new(window, cx));
        let this = cx.weak_entity();
        let send: Rc<dyn Fn(&mut Window, &mut App)> = {
            let input = input.clone();
            Rc::new(move |window, cx| {
                let text = input.read(cx).value().trim().to_owned();
                if text.is_empty() {
                    return;
                }
                input.update(cx, |state, cx| state.set_value("", window, cx));
                this.update(cx, |this, cx| {
                    this.session.send_chat(text.clone());
                    this.chat.push(ChatLine {
                        name: "me".into(),
                        text,
                        time: now(),
                    });
                    cx.notify();
                })
                .ok();
            })
        };
        let view = cx.weak_entity();
        let title = self.peer_label();
        let field = input.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.text_size(px(14.));
            let muted = cx.theme().muted_foreground;
            let lines: Vec<AnyElement> = view
                .upgrade()
                .map(|v| {
                    v.read(cx)
                        .chat
                        .iter()
                        .map(|line| {
                            v_flex()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(muted)
                                        .child(format!("{} {}", line.name, line.time)),
                                )
                                .child(line.text.clone())
                                .into_any_element()
                        })
                        .collect()
                })
                .unwrap_or_default();
            let (click, enter) = (send.clone(), send.clone());
            dialog
                .title(title.clone())
                .w(px(420.))
                .child(
                    v_flex()
                        .id("chat-lines")
                        .gap_2()
                        .h(px(260.))
                        .overflow_y_scroll()
                        .children(lines),
                )
                .footer(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(&field)))
                        .child(
                            Button::new("chat-send")
                                .primary()
                                .label(translate("Send"))
                                .on_click(move |_, window, cx| click(window, cx)),
                        ),
                )
                .on_ok(move |_, window, cx| {
                    enter(window, cx);
                    false
                })
        });
        input.update(cx, |state, cx| state.focus(window, cx));
    }

    // ----- connection diagnostics (src/ui/diagnostics.tis) -----

    fn update_diagnostic(&mut self, d: Diagnostic) {
        if matches!(d, Diagnostic::Starting) {
            self.peer.privacy_screen = false;
            self.perms.privacy_screen = true;
        }
        let r = &mut self.diagnostic;
        match d {
            Diagnostic::Starting => *r = DiagnosticReport {
                state: Some("正在建立连接"),
                ..Default::default()
            },
            Diagnostic::Ended => {
                if !r.failed {
                    r.state = Some("连接已结束");
                }
            }
            Diagnostic::Failed(category) => {
                *r = DiagnosticReport {
                    state: Some("线路建立失败"),
                    reason: Some(match category {
                        "id" => "设备 ID 未找到",
                        "offline" => "对方设备离线",
                        "key" => "密钥不匹配",
                        "rendezvous" => "协商服务未建立连接",
                        "direct-failed" => "未能建立直连",
                        "relay-failed" => "中继连接失败",
                        _ => "未能确定失败原因",
                    }),
                    failed: true,
                    ..Default::default()
                }
            }
            Diagnostic::Established {
                route,
                secured,
                direct,
                transport,
            } => {
                *r = DiagnosticReport {
                    state: Some("线路已建立"),
                    route: Some(if direct { "直连" } else { "中继" }),
                    reason: match route {
                        "address" => Some("按输入的地址直接连接"),
                        "direct" => Some("双方已建立直连"),
                        "policy" => Some("本次会话要求走中继"),
                        "websocket" => Some("通过 WebSocket 中继传输"),
                        "server" => Some("协商服务返回了中继线路"),
                        "ice" => Some("WebRTC 未确认直连线路，按中继报告"),
                        "fallback" => Some("可用的直连方式未连通，已回退到中继"),
                        "secure-fallback" => Some("WebRTC 安全握手未完成，已回退到中继"),
                        _ => None,
                    },
                    protocol: match transport {
                        "TCP" | "Relay" => Some("TCP"),
                        "UDP" => Some("UDP"),
                        "IPv6" => Some("UDP / IPv6"),
                        "WebSocket" => Some("WebSocket"),
                        "WebRTC" => Some("WebRTC"),
                        "WebRTC/IPv6" => Some("WebRTC / IPv6"),
                        _ => None,
                    },
                    secured: Some(if secured { "已建立安全会话" } else { "未建立安全会话" }),
                    ..Default::default()
                }
            }
        }
    }

    fn update_diagnostic_metrics(&mut self, q: &Quality) {
        let r = &mut self.diagnostic;
        if r.route.is_none() || r.state != Some("线路已建立") {
            return;
        }
        if let Some(speed) = q.speed.as_ref().filter(|s| s.ends_with("kB/s")) {
            r.metrics[0] = Some(speed.clone());
        }
        if let Some(fps) = q.fps.filter(|f| *f >= 0) {
            r.metrics[1] = Some(format!("{fps} FPS"));
        }
        if let Some(delay) = q.delay.filter(|d| *d > 0) {
            r.metrics[2] = Some(format!("{delay} ms"));
        }
        if let Some(bitrate) = q.bitrate.filter(|b| *b > 0) {
            r.metrics[3] = Some(format!("{bitrate} kb/s"));
        }
        if let Some(codec) = q.codec.as_ref() {
            r.metrics[4] = Some(codec.clone());
        }
    }

    fn diagnostic_text(&self, failed: bool) -> String {
        let r = &self.diagnostic;
        let missing = "未取得数据";
        let or = |v: Option<&str>| v.unwrap_or(missing).to_owned();
        let m = |i: usize| r.metrics[i].clone().unwrap_or_else(|| missing.to_owned());
        [
            "Hb2cpcDesk 连接诊断".to_owned(),
            format!("状态：{}", if failed { "发生会话错误" } else { r.state.unwrap_or("未建立连接") }),
            format!("线路：{}", or(r.route)),
            format!("原因：{}", or(r.reason)),
            format!("传输：{}", or(r.protocol)),
            format!("安全会话：{}", or(r.secured)),
            format!("往返延迟：{}", m(2)),
            "丢包率：当前传输层未提供".to_owned(),
            format!("接收速度：{}", m(0)),
            format!("画面帧率：{}", m(1)),
            format!("目标码率：{}", m(3)),
            format!("编解码：{}", m(4)),
        ]
        .join("\n")
    }

    fn show_diagnostics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.text_size(px(14.));
            let text = view
                .upgrade()
                .map(|v| v.read(cx).diagnostic_text(false))
                .unwrap_or_default();
            let export = view.clone();
            dialog
                .title("连接诊断")
                .w(px(420.))
                .child(
                    div()
                        .py_2()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_size(px(13.))
                        .whitespace_normal()
                        .children(text.lines().map(|l| div().child(l.to_owned()))),
                )
                .footer(
                    h_flex().w_full().justify_end().child(
                        Button::new("export-diagnostics")
                            .outline()
                            .label("导出脱敏报告")
                            .on_click(move |_, _, cx| {
                                export
                                    .update(cx, |this, cx| this.export_diagnostics(false, cx))
                                    .ok();
                            }),
                    ),
                )
        });
    }

    pub fn export_diagnostics(&mut self, failed: bool, cx: &mut App) {
        let report = self.diagnostic_text(failed);
        let rx = cx.prompt_for_new_path(&documents_dir(), Some("Hb2cpcDesk-连接诊断.txt"));
        cx.spawn(async move |_| {
            if let Ok(Ok(Some(path))) = rx.await {
                if let Err(err) = std::fs::write(&path, report) {
                    log::warn!("Could not save connection diagnostics: {err}");
                }
            }
        })
        .detach();
    }

    // ----- toolbar -----

    fn peer_label(&self) -> String {
        let alias = self.session.get_option("alias".into());
        if alias.is_empty() {
            format_id(&self.session.get_id())
        } else {
            alias
        }
    }

    fn cursor_embedded(&self) -> bool {
        let i = self.peer.current_display.max(0) as usize;
        self.peer.displays.get(i).is_some_and(|d| d.cursor_embedded)
    }

    fn file_copy_paste_supported(&self) -> bool {
        if !version_at_least(&self.peer.version, "1.2.4") {
            return cfg!(windows) && self.peer.platform == "Windows";
        }
        cfg!(any(windows, feature = "unix-file-copy-paste"))
            && self
                .peer
                .additions
                .get("has_file_clipboard")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
    }

    fn display_menu(&self, menu: PopupMenu, view: WeakEntity<Self>) -> PopupMenu {
        let s = &self.session;
        let item = |label: String, checked: bool, f: Rc<dyn Fn(&mut Self, &mut Window, &mut Context<Self>)>| {
            let view = view.clone();
            PopupMenuItem::new(label).checked(checked).on_click(move |_, window, cx| {
                let f = f.clone();
                view.update(cx, |this, cx| f(this, window, cx)).ok();
            })
        };
        let style = self.view_style();
        let quality = {
            let q = s.get_image_quality();
            if q.is_empty() { "balanced".to_owned() } else { q }
        };
        let mut menu = menu.min_w(px(200.));
        for (id, label) in [("adaptive", "适应窗口"), ("original", "原始大小")] {
            menu = menu.item(item(label.into(), style == id, Rc::new(move |this, _, cx| {
                this.session.save_view_style(id.into());
                cx.notify();
            })));
        }
        menu = menu.separator();
        for (id, label) in [("best", "清晰优先"), ("balanced", "均衡"), ("low", "流畅优先")] {
            menu = menu.item(item(label.into(), quality == id, Rc::new(move |this, _, _| {
                this.session.save_image_quality(id.into());
            })));
        }
        menu = menu
            .item(item("自定义画质…".into(), quality == "custom", Rc::new(|this, window, cx| {
                this.custom_quality(window, cx)
            })))
            .separator();
        menu
    }

    fn codec_menu(menu: PopupMenu, view: WeakEntity<Self>, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
        let Some((codec, codecs)) = view.upgrade().map(|v| {
            let s = &v.read(cx).session;
            let c = s.get_option("codec-preference".into());
            (if c.is_empty() { "auto".to_owned() } else { c }, s.alternative_codecs())
        }) else {
            return menu;
        };
        let options = [
            ("auto", "自动", true),
            ("vp8", "VP8", codecs.0),
            ("vp9", "VP9", true),
            ("av1", "AV1", codecs.1),
            ("h264", "H.264", codecs.2),
            ("h265", "H.265", codecs.3),
        ];
        let current = options.iter().find(|o| o.0 == codec).map_or("自动", |o| o.1);
        menu.submenu(format!("编解码 · {current}"), window, cx, move |mut sub, _, _| {
            sub = sub.min_w(px(140.));
            for (id, label, shown) in options {
                if shown {
                    let view = view.clone();
                    sub = sub.item(PopupMenuItem::new(label).checked(codec == id).on_click(move |_, _, cx| {
                        view.update(cx, |this, _| {
                            this.session.set_option("codec-preference".into(), id.into());
                            this.session.update_supported_decodings();
                        })
                        .ok();
                    }));
                }
            }
            sub
        })
    }

    fn display_toggles(&self, menu: PopupMenu, view: WeakEntity<Self>) -> PopupMenu {
        let s = &self.session;
        let item = |label: String, checked: bool, f: Rc<dyn Fn(&mut Self, &mut Window, &mut Context<Self>)>| {
            let view = view.clone();
            PopupMenuItem::new(label).checked(checked).on_click(move |_, window, cx| {
                let f = f.clone();
                view.update(cx, |this, cx| f(this, window, cx)).ok();
            })
        };
        let mut menu = menu.separator();
        let p = &self.perms;
        let toggles = [
            ("show-remote-cursor", translate("Show remote cursor"), !self.cursor_embedded()),
            ("disable-audio", translate("Mute"), p.audio),
            (
                "enable-file-copy-paste",
                translate("Enable file copy and paste"),
                self.file_copy_paste_supported() && p.file,
            ),
            ("disable-clipboard", translate("Disable clipboard"), p.keyboard && p.clipboard),
            ("show-quality-monitor", "显示连接质量".to_owned(), true),
            (
                "i444",
                translate("True color (4:4:4)"),
                version_at_least(&self.peer.version, "1.2.4"),
            ),
        ];
        for (id, label, shown) in toggles {
            if shown {
                menu = menu.item(item(label, s.get_toggle_option(id.into()), Rc::new(move |this, _, cx| {
                    this.session.toggle_option(id.into());
                    if id == "i444" {
                        this.session.update_supported_decodings();
                    }
                    cx.notify();
                })));
            }
        }
        menu
    }

    fn action_menu(&self, menu: PopupMenu, view: WeakEntity<Self>) -> PopupMenu {
        let item = |label: &str, f: Rc<dyn Fn(&mut Self, &mut Window, &mut Context<Self>)>| {
            let view = view.clone();
            PopupMenuItem::new(label.to_owned()).on_click(move |_, window, cx| {
                let f = f.clone();
                view.update(cx, |this, cx| f(this, window, cx)).ok();
            })
        };
        let (p, platform) = (&self.perms, self.peer.platform.as_str());
        let mut menu = menu.min_w(px(180.));
        if p.keyboard && (platform == "Linux" || self.peer.sas_enabled) {
            menu = menu.item(item("发送 Ctrl+Alt+Del", Rc::new(|this, _, _| this.session.ctrl_alt_del())));
        }
        if p.keyboard {
            menu = menu.item(item("锁定远程电脑", Rc::new(|this, _, _| this.session.lock_screen())));
        }
        if self.peer.privacy_screen && p.privacy_screen {
            let enabled = self.session.get_toggle_option("privacy-mode".into());
            menu = menu.item(item("隐私屏", Rc::new(|this, _, _| {
                if this.peer.privacy_screen && this.perms.privacy_screen {
                    let on = !this.session.get_toggle_option("privacy-mode".into());
                    this.session.toggle_privacy_mode(String::new(), on);
                }
            })).checked(enabled));
        }
        if p.restart && matches!(platform, "Linux" | "Windows" | "Mac OS") {
            menu = menu.item(item("重启远程电脑", Rc::new(|this, window, cx| this.confirm_restart(window, cx))));
        }
        menu = menu.separator();
        if p.keyboard {
            menu = menu
                .item(item("输入远程系统密码", Rc::new(|this, window, cx| this.os_password(window, cx))))
                .item(item("设置远程系统密码…", Rc::new(|this, window, cx| {
                    this.edit_os_password(false, window, cx)
                })));
        }
        if self.session.is_screenshot_supported() {
            menu = menu.item(item("截图", Rc::new(|this, _, _| {
                this.session.take_screenshot(this.peer.current_display, String::new())
            })));
        }
        menu.item(item("刷新画面", Rc::new(|this, _, _| this.session.refresh_video(0))))
            .item(item("连接诊断…", Rc::new(|this, window, cx| this.show_diagnostics(window, cx))))
    }

    fn keyboard_menu(&self, menu: PopupMenu, view: WeakEntity<Self>) -> PopupMenu {
        let current = self.session.get_keyboard_mode();
        let mut menu = menu.min_w(px(140.));
        for (id, label) in [("legacy", "Legacy mode"), ("map", "Map mode"), ("translate", "Translate mode")] {
            if id != "legacy" && !self.session.is_keyboard_mode_supported(id.into()) {
                continue;
            }
            let view = view.clone();
            menu = menu.item(
                PopupMenuItem::new(translate(label))
                    .checked(current == id)
                    .on_click(move |_, _, cx| {
                        view.update(cx, |this, _| {
                            this.session.save_keyboard_mode(id.into());
                            if this.entered {
                                this.session.enter(id.into());
                            }
                        })
                        .ok();
                    }),
            );
        }
        menu
    }

    fn render_toolbar(&self, fullscreen: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = Palette::get(cx.theme().mode.is_dark());
        let view = cx.weak_entity();
        let (secure, title) = match &self.conn {
            Some((secured, direct, stream)) => {
                let what = match (secured, direct) {
                    (true, true) => "Direct and encrypted connection",
                    (true, false) => "Relayed and encrypted connection",
                    (false, true) => "Direct and unencrypted connection",
                    (false, false) => "Relayed and unencrypted connection",
                };
                let stream = if stream == "Relay" { "TCP" } else { stream.as_str() };
                let mut title = translate(what);
                if !stream.is_empty() {
                    title += &format!(" ({stream})");
                }
                (*secured, title)
            }
            None => (false, String::new()),
        };
        let mut title = title;
        if !self.peer.hostname.is_empty() {
            title += &format!("\n{}@{}", self.peer.username, self.peer.hostname);
        }
        let tool = |id: &'static str, icon: &'static str, label: Option<&'static str>| {
            let b = Button::new(id).ghost().small().icon(path_icon(icon));
            match label {
                Some(l) => b.label(l),
                None => b,
            }
        };
        let screens = (self.peer.displays.len() > 1).then(|| {
            h_flex().occlude().gap_1().children((0..self.peer.displays.len()).map(|i| {
                let current = self.peer.current_display == i as i32;
                Button::new(("screen", i))
                    .small()
                    .when(current, |b| b.primary())
                    .when(!current, |b| b.ghost())
                    .label((i + 1).to_string())
                    .on_click(cx.listener(move |this, _, _, _| {
                        if this.peer.current_display != i as i32 {
                            this.session.switch_display(i as i32);
                        }
                    }))
            }))
        });
        let (v1, v2, v3) = (view.clone(), view.clone(), view.clone());
        // Occluding keeps the title bar's drag area from taking the press on Windows.
        let buttons = h_flex()
            .occlude()
            .gap_1()
            .child(tool("display", icons::DISPLAY, Some("显示")).dropdown_menu(move |menu, window, cx| {
                let menu = menu_height(menu, window);
                match v1.upgrade() {
                    Some(v) => {
                        let menu = v.read(cx).display_menu(menu, v1.clone());
                        let menu = Self::codec_menu(menu, v1.clone(), window, cx);
                        v.read(cx).display_toggles(menu, v1.clone())
                    }
                    None => menu,
                }
            }))
            .when(self.perms.file, |this| {
                this.child(
                    tool("transfer", icons::FOLDER_UP, Some("传文件"))
                        .on_click(cx.listener(|this, _, window, cx| this.open_files(window, cx))),
                )
            })
            .when(self.perms.recording && self.show_recording_button, |this| {
                this.child(
                    tool(
                        "recording",
                        icons::RECORD,
                        Some(if self.recording { "录制中" } else { "录屏" }),
                    )
                    .when(self.recording, |b| b.primary())
                    .tooltip(if self.recording { "停止录制" } else { "开始录制" })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_recording(cx))),
                )
            })
            .child(tool("action", icons::BOLT, Some("操作")).dropdown_menu(move |menu, window, cx| {
                let menu = menu_height(menu, window);
                match v2.upgrade() {
                    Some(v) => v.read(cx).action_menu(menu, v2.clone()),
                    None => menu,
                }
            }))
            .when(self.perms.keyboard, |this| {
                this.child(
                    tool("keyboard", icons::KEYBOARD, None)
                        .tooltip("键盘模式")
                        .dropdown_menu(move |menu, window, cx| {
                            let menu = menu_height(menu, window);
                            match v3.upgrade() {
                    Some(v) => v.read(cx).keyboard_menu(menu, v3.clone()),
                    None => menu,
                }
                        }),
                )
            })
            .child(
                tool("fullscreen", icons::FULLSCREEN, None)
                    .tooltip(if fullscreen { "退出全屏" } else { "全屏" })
                    .on_click(|_, window, _| window.toggle_fullscreen()),
            );
        let peer = h_flex()
            .id("peer")
            .gap_2()
            .when(!title.is_empty(), |this| {
                this.tooltip(move |window, cx| Tooltip::new(title.clone()).build(window, cx))
            })
            .child(
                path_icon(icons::SHIELD)
                    .size(px(15.))
                    .text_color(if secure { p.positive } else { p.danger }),
            )
            .child(div().font_weight(FontWeight::SEMIBOLD).child(self.peer_label()));
        let content = h_flex()
            .w_full()
            .gap_3()
            .child(peer)
            .children(screens)
            .child(div().w(px(1.)).h(px(16.)).bg(p.border))
            .child(buttons);
        if fullscreen {
            h_flex()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                // Covers the remote screen, so that a press here does not reach the peer.
                .occlude()
                .h(px(TOOLBAR_H))
                .pl_3()
                .bg(p.bg)
                .border_b_1()
                .border_color(p.border)
                .child(content)
                .child(self.render_fullscreen_controls(cx))
                .into_any_element()
        } else {
            TitleBar::new()
                .bg(p.bg)
                .border_color(p.border)
                .child(content)
                .into_any_element()
        }
    }

    /// The window buttons while the title bar, which has its own, is not shown. They need click
    /// handlers: Windows has no caption buttons in a fullscreen window.
    fn render_fullscreen_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (hover, danger, danger_fg) = (theme.secondary_hover, theme.danger, theme.danger_foreground);
        let control = |id: &'static str, icon: IconName, tip: &'static str| {
            div()
                .id(id)
                .w(px(TOOLBAR_H))
                .h_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                .child(Icon::new(icon).small())
        };
        h_flex()
            .h_full()
            .flex_shrink_0()
            .child(
                control("fullscreen-minimize", IconName::WindowMinimize, "最小化")
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toolbar_peek = false;
                        window.minimize_window();
                        cx.notify();
                    })),
            )
            .child(
                control("fullscreen-restore", IconName::WindowRestore, "退出全屏")
                    .hover(move |s| s.bg(hover))
                    .on_click(|_, window, _| window.toggle_fullscreen()),
            )
            .child(
                control("fullscreen-close", IconName::WindowClose, "关闭")
                    .hover(move |s| s.bg(danger).text_color(danger_fg))
                    .on_click(cx.listener(|this, _, window, _| {
                        this.closing(window);
                        this.session.close();
                        window.remove_window();
                    })),
            )
    }

    fn render_quality(&self, top: Pixels) -> Option<impl IntoElement> {
        if !self.session.get_toggle_option("show-quality-monitor".into()) {
            return None;
        }
        let q = &self.quality;
        Some(
            v_flex()
                .absolute()
                .top(top)
                .right_2()
                .p_2()
                .rounded(px(6.))
                .bg(black().opacity(0.6))
                .text_color(white())
                .text_size(px(13.))
                .child(format!("Speed: {}", q[0]))
                .child(format!("FPS: {}", q[1]))
                .child(format!("Delay: {} ms", q[2]))
                .child(format!("Target Bitrate: {}kb", q[3]))
                .child(format!("Codec: {}", q[4]))
                .child(format!("Chroma: {}", q[5])),
        )
    }
}

impl Render for RemoteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_grab(window, cx);
        #[cfg(windows)]
        self.apply_native_cursor(window);
        let fullscreen = window.is_fullscreen();
        if !fullscreen {
            self.toolbar_peek = false;
        }
        let view = cx.weak_entity();
        let frame = self.frame.clone();
        let display = self.display;
        let style = self.view_style();
        let layout = self.layout.clone();
        let overlay = (self.remote_moved && !self.display.is_some_and(|d| d.cursor_embedded))
            .then(|| {
                let c = self.cursors.get(&self.cursor_id?)?;
                let (x, y) = self.cursor_pos?;
                Some((c.image.clone(), c.hotx, c.hoty, c.w, c.h, x, y))
            })
            .flatten();
        let cursor_factor = self.cursor_scale(1.);
        let video = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |area, hitbox, window, _| {
                window.set_cursor_style(CursorStyle::Arrow, &hitbox);
                let fit = display.map(|d| {
                    compute_layout(&style, area, d, window.scale_factor(), window.mouse_position())
                });
                layout.set(fit);
                if let (Some(frame), Some(fit)) = (frame, fit) {
                    window
                        .paint_image(area, fit.rect, Corners::default(), frame, 0, false)
                        .ok();
                }
                if let (Some((image, hotx, hoty, w, h, x, y)), Some(fit), Some(d)) =
                    (overlay, fit, display)
                {
                    let kc = fit.k * cursor_factor;
                    let origin = point(
                        fit.rect.origin.x + px((x - d.x) as f32 * fit.k - hotx as f32 * kc),
                        fit.rect.origin.y + px((y - d.y) as f32 * fit.k - hoty as f32 * kc),
                    );
                    let bounds = Bounds::new(origin, size(px(w as f32 * kc), px(h as f32 * kc)));
                    window
                        .paint_image(area, bounds, Corners::default(), image, 0, false)
                        .ok();
                }
                let (v, hb) = (view.clone(), hitbox.clone());
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let hovered = hb.is_hovered(window);
                        v.update(cx, |this, cx| this.mouse_move(e, hovered, window, cx)).ok();
                    }
                });
                let (v, hb) = (view.clone(), hitbox.clone());
                window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let hovered = hb.is_hovered(window);
                        v.update(cx, |this, cx| this.mouse_down(e, hovered, window, cx)).ok();
                    }
                });
                let v = view.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        v.update(cx, |this, _| this.mouse_up(e)).ok();
                    }
                });
                let (v, hb) = (view.clone(), hitbox.clone());
                window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let hovered = hb.is_hovered(window);
                        v.update(cx, |this, _| this.scroll(e, hovered)).ok();
                    }
                });
                let v = view.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, _, window, cx| {
                    v.update(cx, |this, cx| {
                        this.hovered = false;
                        this.sync_grab(window, cx);
                    })
                    .ok();
                });
            },
        )
        .size_full();
        let show_toolbar = !fullscreen || self.toolbar_peek;
        let quality_top = if fullscreen && show_toolbar { px(TOOLBAR_H + 8.) } else { px(8.) };
        v_flex()
            .size_full()
            .relative()
            .bg(black())
            .when(!fullscreen, |this| this.child(self.render_toolbar(false, cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .overflow_hidden()
                    .child(video)
                    .children(self.render_quality(quality_top)),
            )
            .when(fullscreen && show_toolbar, |this| {
                this.child(self.render_toolbar(true, cx))
            })
    }
}

/// The root of the desktop's file-transfer window.
struct DesktopFiles {
    title: String,
    files: Entity<FileTransfer>,
}

impl Render for DesktopFiles {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(cx.theme().mode.is_dark());
        v_flex()
            .size_full()
            .bg(p.gray_bg)
            .text_color(p.text)
            .font_family(cx.theme().font_family.clone())
            .text_size(px(14.))
            .child(TitleBar::new().bg(p.bg).border_color(p.border).child(self.title.clone()))
            .child(div().flex_1().min_h_0().child(self.files.clone()))
    }
}

/// `adaptDisplay`: where the remote screen goes inside `area`. A screen larger than the
/// area at its scale follows the pointer, so every part of it can be reached.
fn compute_layout(
    style: &str,
    area: Bounds<Pixels>,
    d: Display,
    scale_factor: f32,
    mouse: Point<Pixels>,
) -> Layout {
    let (vw, vh) = (f32::from(area.size.width), f32::from(area.size.height));
    let (w, h) = (d.w.max(1) as f32, d.h.max(1) as f32);
    let fit = (vw / w).min(vh / h);
    let one = 1. / scale_factor.max(0.1);
    let k = match style {
        "adaptive" => fit,
        "shrink" => fit.min(one),
        "stretch" => fit.max(one),
        _ => one,
    }
    .max(0.01);
    let (iw, ih) = (w * k, h * k);
    let offset = |view: f32, image: f32, at: f32| {
        if image <= view {
            (view - image) / 2.
        } else {
            -(image - view) * (at / view).clamp(0., 1.)
        }
    };
    let x = offset(vw, iw, f32::from(mouse.x - area.origin.x));
    let y = offset(vh, ih, f32::from(mouse.y - area.origin.y));
    Layout {
        area,
        rect: Bounds::new(
            point(area.origin.x + px(x.round()), area.origin.y + px(y.round())),
            size(px(iw), px(ih)),
        ),
        k,
    }
}

/// gpui-component caps a long menu (the display menu is one) at half the window and opens
/// it scrolled to its first checked item, which hides the items above that one.
fn menu_height(menu: PopupMenu, window: &Window) -> PopupMenu {
    let height = window.viewport_size().height - px(64.);
    menu.max_h(height.max(px(240.)))
}

fn sign(v: f32) -> f32 {
    if v > 0. {
        1.
    } else if v < 0. {
        -1.
    } else {
        0.
    }
}

fn button_bit(button: MouseButton) -> Option<i32> {
    Some(match button {
        MouseButton::Left => MOUSE_BUTTON_LEFT,
        MouseButton::Right => MOUSE_BUTTON_RIGHT,
        MouseButton::Middle => MOUSE_BUTTON_WHEEL,
        MouseButton::Navigate(NavigationDirection::Back) => MOUSE_BUTTON_BACK,
        MouseButton::Navigate(NavigationDirection::Forward) => MOUSE_BUTTON_FORWARD,
    })
}

fn saved_bounds() -> Option<(Bounds<Pixels>, bool)> {
    let v: Vec<f32> = LocalConfig::get_option(SIZE_OPTION)
        .split(',')
        .filter_map(|v| v.parse().ok())
        .collect();
    match v[..] {
        [x, y, w, h, max] if w >= 480. && h >= 300. => Some((
            Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
            max > 0.,
        )),
        _ => None,
    }
}

fn version_at_least(version: &str, min: &str) -> bool {
    hbb_common::get_version_number(version) >= hbb_common::get_version_number(min)
}

fn now() -> String {
    hbb_common::chrono::Local::now().format("%H:%M").to_string()
}

fn documents_dir() -> std::path::PathBuf {
    let home = hbb_common::config::Config::get_home();
    let docs = home.join("Documents");
    if docs.is_dir() {
        docs
    } else {
        home
    }
}

fn dialog_buttons(on_ok: impl Fn(&mut Window, &mut App) + 'static) -> impl IntoElement {
    h_flex()
        .w_full()
        .justify_end()
        .gap_2()
        .child(
            Button::new("dialog-cancel")
                .outline()
                .label(translate("Cancel"))
                .on_click(|_, window, cx| window.close_dialog(cx)),
        )
        .child(
            Button::new("dialog-ok")
                .primary()
                .label(translate("OK"))
                .on_click(move |_, window, cx| {
                    on_ok(window, cx);
                    window.close_dialog(cx);
                }),
        )
}

/// `start_personal_file_transfer`: the new window joins with this session's one-time token
/// (passed over stdin, never on the command line), or waits for the peer's approval.
#[cfg(all(windows, feature = "personal-lite"))]
fn start_personal_file_transfer(session: &GpuiSession, id: &str) -> std::io::Result<()> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    use super::session::{PERSONAL_TRANSFER_APPROVAL_ARG, PERSONAL_TRANSFER_TOKEN_ARG};

    let connected = session.connection_round_state.lock().unwrap().is_connected();
    let (authorized, token) = {
        let lc = session.lc.read().unwrap();
        let authorized = connected && lc.peer_info.is_some();
        (authorized, authorized.then(|| lc.get_conn_token()).flatten())
    };
    let Some(token) = token else {
        if authorized {
            crate::run_me(vec!["--file-transfer", id, "", PERSONAL_TRANSFER_APPROVAL_ARG])?;
        } else {
            crate::run_me(vec!["--file-transfer", id])?;
        }
        return Ok(());
    };
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--file-transfer", id, "", PERSONAL_TRANSFER_TOKEN_ARG])
        .stdin(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or(std::io::ErrorKind::BrokenPipe)?
        .write_all(token.as_bytes())
}
