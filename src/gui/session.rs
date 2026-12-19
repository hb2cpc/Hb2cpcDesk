//! The window of a remote desktop, file-transfer, TCP-tunnel or RDP-tunnel session, drawn
//! with GPUI: the login prompts and message boxes (src/ui/common.tis and src/ui/msgbox.tis
//! before) around the pages in remote.rs, file_transfer.rs and port_forward.rs.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, RwLock,
    },
    time::Duration,
};

use hbb_common::{
    log,
    rendezvous_proto::ConnType,
    tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender},
};
use ::base::message_proto::*;
use ui_gpui::{
    gpui_kit::{
    self,
    component::{
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        h_flex,
        input::{Input, InputState},
        spinner::Spinner,
        v_flex, ActiveTheme as _, TitleBar, WindowExt as _,
    },
    prelude::FluentBuilder as _,
    *,
    },
    image::{Frame, RgbaImage},
};

use super::{
    apply_theme,
    file_transfer::FileTransfer,
    is_dark,
    port_forward::PortForward,
    remote::{Diagnostic, Peer, Quality, RemoteEvent, RemoteView},
    translate, Palette, APP_NAME, ICON_PNG,
};
use crate::{
    client::{Interface, QualityStatus},
    ui_session_interface::{InvokeUiSession, Session},
};

pub(crate) type GpuiSession = Session<GpuiHandler>;

#[cfg(all(windows, feature = "personal-lite"))]
pub(crate) const PERSONAL_TRANSFER_TOKEN_ARG: &str = "--personal-transfer-token";

#[cfg(all(windows, feature = "personal-lite"))]
pub(crate) const PERSONAL_TRANSFER_APPROVAL_ARG: &str = "--personal-transfer-approval";

#[cfg(all(windows, feature = "personal-lite"))]
fn waits_for_personal_transfer_approval(
    msgtype: &str,
    args: impl IntoIterator<Item = std::ffi::OsString>,
) -> bool {
    matches!(msgtype, "input-password" | "re-input-password")
        && args.into_iter().any(|arg| arg == PERSONAL_TRANSFER_APPROVAL_ARG)
}

#[cfg(all(windows, feature = "personal-lite"))]
fn read_personal_transfer_token(input: impl std::io::Read) -> std::io::Result<String> {
    use std::io::Read;

    const MAX_TOKEN_LEN: usize = 4096;
    let mut token = String::new();
    input.take((MAX_TOKEN_LEN + 1) as u64).read_to_string(&mut token)?;
    if token.len() > MAX_TOKEN_LEN {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(token)
}

pub(crate) enum FileEvent {
    Folder {
        id: i32,
        path: String,
        entries: Vec<FileEntry>,
    },
    Progress {
        id: i32,
        file_num: i32,
        speed: f64,
        finished_size: f64,
    },
    Done {
        id: i32,
        file_num: i32,
    },
    Error {
        id: i32,
        err: String,
        file_num: i32,
    },
    ClearAll,
    LoadLastJob {
        id: i32,
        path: String,
        to: String,
        file_num: i32,
        show_hidden: bool,
        is_remote: bool,
        auto_start: bool,
    },
    ConfirmDelete {
        id: i32,
        i: i32,
        name: String,
    },
    Override {
        id: i32,
        file_num: i32,
        to: String,
        is_upload: bool,
        is_identical: bool,
    },
    UpdateList,
}

enum Event {
    Msgbox {
        kind: String,
        title: String,
        text: String,
        link: String,
        retry: bool,
    },
    CancelMsgbox(String),
    /// Logged in, or the displays changed: a tunnel window gets out of the way.
    LoggedIn,
    Files(FileEvent),
    Remote(RemoteEvent),
}

#[derive(Clone, Default)]
pub(crate) struct GpuiHandler {
    tx: Arc<Mutex<Option<UnboundedSender<Event>>>>,
    /// The newest decoded frame; the window takes it when it gets round to painting.
    frame: Arc<Mutex<Option<Arc<RenderImage>>>>,
    frame_pending: Arc<AtomicBool>,
}

impl GpuiHandler {
    pub fn take_frame(&self) -> Option<Arc<RenderImage>> {
        self.frame_pending.store(false, Ordering::Release);
        self.frame.lock().unwrap().take()
    }

    fn remote(&self, event: RemoteEvent) {
        self.send(Event::Remote(event));
    }

    fn send(&self, event: Event) {
        if let Some(tx) = self.tx.lock().unwrap().as_ref() {
            // The receiver only goes away when the window has closed.
            tx.send(event).ok();
        }
    }

    fn files(&self, event: FileEvent) {
        self.send(Event::Files(event));
    }
}

impl InvokeUiSession for GpuiHandler {
    fn set_cursor_data(&self, cd: CursorData) {
        self.remote(RemoteEvent::CursorData(cd));
    }

    fn set_cursor_id(&self, id: String) {
        if let Ok(id) = id.parse() {
            self.remote(RemoteEvent::CursorId(id));
        }
    }

    fn set_cursor_position(&self, cp: CursorPosition) {
        self.remote(RemoteEvent::CursorPosition(cp.x, cp.y));
    }

    fn set_display(&self, x: i32, y: i32, w: i32, h: i32, cursor_embedded: bool, scale: f64) {
        self.remote(RemoteEvent::Display {
            x,
            y,
            w,
            h,
            cursor_embedded,
            scale,
        });
    }

    fn switch_display(&self, display: &SwitchDisplay) {
        self.remote(RemoteEvent::CurrentDisplay(display.display));
    }

    fn set_peer_info(&self, pi: &PeerInfo) {
        self.send(Event::LoggedIn);
        self.remote(RemoteEvent::PeerInfo(Peer {
            username: pi.username.clone(),
            hostname: pi.hostname.clone(),
            platform: pi.platform.clone(),
            version: pi.version.clone(),
            displays: pi.displays.clone(),
            current_display: pi.current_display,
            sas_enabled: pi.sas_enabled,
            privacy_screen: pi.features.as_ref().is_some_and(|features| features.privacy_mode),
            additions: serde_json::from_str(&pi.platform_additions).unwrap_or_default(),
        }));
    }

    fn set_displays(&self, displays: &Vec<DisplayInfo>) {
        self.send(Event::LoggedIn);
        self.remote(RemoteEvent::Displays(displays.clone()));
    }

    fn set_platform_additions(&self, _data: &str) {}

    fn on_connected(&self, conn_type: ConnType) {
        if conn_type == ConnType::DEFAULT_CONN {
            crate::keyboard::client::start_grab_loop();
        }
    }

    fn update_privacy_mode(&self) {
        self.remote(RemoteEvent::PrivacyScreenChanged);
    }

    fn set_permission(&self, name: &str, value: bool) {
        self.remote(RemoteEvent::Permission(name.to_owned(), value));
    }

    fn close_success(&self) {
        self.msgbox("", "", "", "", false);
    }

    fn update_quality_status(&self, qs: QualityStatus) {
        self.remote(RemoteEvent::Quality(Quality {
            speed: qs.speed,
            fps: qs.fps.values().next().copied(),
            delay: qs.delay,
            bitrate: qs.target_bitrate,
            codec: qs.codec_format.map(|c| c.to_string()),
            chroma: qs.chroma,
        }));
    }

    fn set_connection_type(&self, is_secured: bool, direct: bool, stream_type: &str) {
        self.remote(RemoteEvent::ConnectionType {
            secured: is_secured,
            direct,
            stream: stream_type.to_owned(),
        });
    }

    #[cfg(feature = "personal-lite")]
    fn connection_diagnostic(&self, event: crate::client::diagnostics::ConnectionDiagnostic) {
        use crate::client::diagnostics::ConnectionDiagnostic as D;
        self.remote(RemoteEvent::Diagnostic(match event {
            D::Starting => Diagnostic::Starting,
            D::Ended => Diagnostic::Ended,
            D::Failed(category) => Diagnostic::Failed(category),
            D::Established {
                route,
                secured,
                direct,
                transport,
            } => Diagnostic::Established {
                route: route.code(),
                secured,
                direct,
                transport,
            },
        }));
    }
    fn set_fingerprint(&self, _fingerprint: String) {}

    fn job_error(&self, id: i32, err: String, file_num: i32) {
        self.files(FileEvent::Error { id, err, file_num });
    }

    fn job_done(&self, id: i32, file_num: i32) {
        self.files(FileEvent::Done { id, file_num });
    }

    fn clear_all_jobs(&self) {
        self.files(FileEvent::ClearAll);
    }

    fn new_message(&self, msg: String) {
        self.remote(RemoteEvent::Message(msg));
    }

    fn update_transfer_list(&self) {
        self.files(FileEvent::UpdateList);
    }

    fn load_last_job(&self, cnt: i32, job_json: &str, auto_start: bool) {
        let Ok(job) = serde_json::from_str::<::base::fs::TransferJobMeta>(job_json) else {
            return;
        };
        let (path, to) = if job.is_remote {
            (job.remote, job.to)
        } else {
            (job.to, job.remote)
        };
        self.files(FileEvent::LoadLastJob {
            id: cnt,
            path,
            to,
            file_num: job.file_num,
            show_hidden: job.show_hidden,
            is_remote: job.is_remote,
            auto_start,
        });
    }

    fn update_folder_files(
        &self,
        id: i32,
        entries: &Vec<FileEntry>,
        path: String,
        _is_local: bool,
        _only_count: bool,
    ) {
        self.files(FileEvent::Folder {
            id,
            path,
            entries: entries.clone(),
        });
    }

    fn confirm_delete_files(&self, id: i32, i: i32, name: String) {
        self.files(FileEvent::ConfirmDelete { id, i, name });
    }

    fn override_file_confirm(
        &self,
        id: i32,
        file_num: i32,
        to: String,
        is_upload: bool,
        is_identical: bool,
    ) {
        self.files(FileEvent::Override {
            id,
            file_num,
            to,
            is_upload,
            is_identical,
        });
    }

    fn update_block_input_state(&self, _on: bool) {}

    fn job_progress(&self, id: i32, file_num: i32, speed: f64, finished_size: f64) {
        self.files(FileEvent::Progress {
            id,
            file_num,
            speed,
            finished_size,
        });
    }

    fn adapt_size(&self) {}

    fn on_rgba(&self, _display: usize, rgba: &mut scrap::ImageRgb) {
        // Decoded as BGRA rows without padding, which is what GPUI paints.
        let (w, h) = (rgba.w as u32, rgba.h as u32);
        let len = (w * h * 4) as usize;
        if w == 0 || h == 0 || rgba.raw.len() < len {
            return;
        }
        let Some(buffer) = RgbaImage::from_raw(w, h, rgba.raw[..len].to_vec()) else {
            return;
        };
        let image = Arc::new(RenderImage::new(vec![Frame::new(buffer)]));
        *self.frame.lock().unwrap() = Some(image);
        if !self.frame_pending.swap(true, Ordering::AcqRel) {
            self.remote(RemoteEvent::Frame);
        }
    }

    fn msgbox(&self, msgtype: &str, title: &str, text: &str, link: &str, retry: bool) {
        #[cfg(all(windows, feature = "personal-lite"))]
        if waits_for_personal_transfer_approval(msgtype, std::env::args_os()) {
            self.send(Event::Msgbox {
                kind: "wait-remote-accept-nook".to_owned(),
                title: "Prompt".to_owned(),
                text: "Please wait for the remote side to accept your session request..."
                    .to_owned(),
                link: String::new(),
                retry: false,
            });
            return;
        }
        self.send(Event::Msgbox {
            kind: msgtype.to_owned(),
            title: title.to_owned(),
            text: text.to_owned(),
            link: link.to_owned(),
            retry,
        });
    }

    fn cancel_msgbox(&self, tag: &str) {
        self.send(Event::CancelMsgbox(tag.to_owned()));
    }

    fn portable_service_running(&self, _running: bool) {}
    fn on_voice_call_started(&self) {}
    fn on_voice_call_closed(&self, _reason: &str) {}
    fn on_voice_call_waiting(&self) {}
    fn set_multiple_windows_session(&self, sessions: Vec<WindowsSession>) {
        self.remote(RemoteEvent::WindowsSessions(
            sessions.into_iter().map(|s| (s.sid, s.name)).collect(),
        ));
    }

    fn set_current_display(&self, disp_idx: i32) {
        self.send(Event::LoggedIn);
        self.remote(RemoteEvent::CurrentDisplay(disp_idx));
    }

    fn update_record_status(&self, start: bool) {
        self.remote(RemoteEvent::RecordStatus(start));
    }

    fn printer_request(&self, id: i32, path: String) {
        self.remote(RemoteEvent::Printer(id, path));
    }

    fn handle_screenshot_resp(&self, _sid: String, msg: String) {
        self.remote(RemoteEvent::Screenshot(msg));
    }
    fn handle_terminal_response(&self, _response: TerminalResponse) {}
}

/// `SciterSession::new` in the Sciter UI before.
fn new_session(cmd: &str, id: String, password: String, args: Vec<String>) -> GpuiSession {
    let force_relay = args.iter().any(|arg| arg == "--relay");
    #[cfg(all(windows, feature = "personal-lite"))]
    let conn_token = if cmd == "--file-transfer"
        && args.iter().any(|arg| arg == PERSONAL_TRANSFER_TOKEN_ARG)
    {
        match read_personal_transfer_token(std::io::stdin().lock()) {
            Ok(token) => Some(token),
            Err(err) => {
                log::warn!("Could not read the file-transfer session token: {err}");
                None
            }
        }
    } else {
        None
    };
    #[cfg(not(all(windows, feature = "personal-lite")))]
    let conn_token = None;
    let session: GpuiSession = Session {
        password,
        args,
        server_keyboard_enabled: Arc::new(RwLock::new(true)),
        server_file_transfer_enabled: Arc::new(RwLock::new(true)),
        server_clipboard_enabled: Arc::new(RwLock::new(true)),
        reconnect_count: Arc::new(AtomicUsize::new(0)),
        ..Default::default()
    };
    let conn_type = match cmd {
        "--file-transfer" => ConnType::FILE_TRANSFER,
        "--port-forward" => ConnType::PORT_FORWARD,
        "--rdp" => ConnType::RDP,
        _ => ConnType::DEFAULT_CONN,
    };
    session
        .lc
        .write()
        .unwrap()
        .initialize(id, conn_type, None, force_relay, None, None, conn_token);
    session
}

/// `--connect`, `--file-transfer`, `--port-forward` and `--rdp`: `args` is the command, the
/// peer ID, an optional password and the rest.
pub fn run_session_window(args: &[String]) {
    let mut iter = args.iter();
    let (Some(cmd), Some(id)) = (iter.next(), iter.next()) else {
        log::error!("Wrong command: {args:?}");
        return;
    };
    let password = iter.next().cloned().unwrap_or_default();
    let session = new_session(cmd, id.clone(), password, iter.cloned().collect());
    let (tx, rx) = unbounded_channel();
    *session.ui_handler.tx.lock().unwrap() = Some(tx);
    if session.lc.read().unwrap().conn_type == ConnType::DEFAULT_CONN {
        // The keyboard hook sends what it grabs through this session.
        *crate::ui::CUR_SESSION.lock().unwrap() = Some(session.clone());
    }
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let options = window_options(&session, cx);
            let opening = gpui_kit::open_window(options, cx, move |window, cx| {
                SessionWindow::new(session, rx, window, cx)
            });
            super::quit_unless_opened(opening, true, cx);
        });
}

fn window_options(session: &GpuiSession, cx: &mut App) -> WindowOptions {
    if !session.is_file_transfer() && !session.is_port_forward() {
        let (bounds, display_id) = RemoteView::window_bounds(cx);
        return WindowOptions {
            window_bounds: Some(bounds),
            display_id,
            window_min_size: Some(gpui::size(px(500.), px(300.))),
            app_id: Some(APP_NAME.to_owned()),
            ..TitleBar::window_options()
        };
    }
    let saved = {
        let lc = session.lc.read().unwrap();
        if session.is_file_transfer() {
            lc.size_ft
        } else {
            lc.size_pf
        }
    };
    let (w, h) = (saved.2 as f32, saved.3 as f32);
    // Closing saves the size even when it was never changed, so the old 960×640 default is
    // stored as is, or scaled by the display when the Sciter UI saved it in physical pixels.
    let old_default = session.is_file_transfer() && w >= 960. && w * 2. == h * 3.;
    let size = if (480. ..=4000.).contains(&w) && (320. ..=3000.).contains(&h) && !old_default {
        size(px(w), px(h))
    } else if session.is_file_transfer() {
        size(px(860.), px(560.))
    } else {
        size(px(960.), px(640.))
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size, cx)),
        window_min_size: Some(gpui::size(px(480.), px(320.))),
        app_id: Some(APP_NAME.to_owned()),
        ..TitleBar::window_options()
    }
}

enum Page {
    Remote(Entity<RemoteView>),
    Files(Entity<FileTransfer>),
    Forward(Entity<PortForward>),
}

pub(crate) struct SessionWindow {
    session: GpuiSession,
    page: Page,
    dark: bool,
    title: String,
    last_msgbox: String,
    reconnect_timeout: Duration,
    retry_epoch: usize,
}

impl SessionWindow {
    fn new(
        session: GpuiSession,
        mut rx: UnboundedReceiver<Event>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let dark = is_dark();
        apply_theme(dark, Some(window), cx);
        let id = session.get_id();
        let title = if session.is_file_transfer() {
            format!("{} · {id}", translate("Transfer file"))
        } else if session.is_rdp() {
            format!("RDP · {id}")
        } else if session.is_port_forward() {
            format!("{} · {id}", translate("TCP tunneling"))
        } else {
            let alias = session.get_option("alias".into());
            if alias.is_empty() { id.clone() } else { alias }
        };
        window.set_window_title(&title);
        cx.new(|cx| {
            let page = if session.is_file_transfer() {
                let s = session.clone();
                Page::Files(cx.new(|cx| FileTransfer::new(s, window, cx)))
            } else if !session.is_port_forward() {
                let s = session.clone();
                Page::Remote(cx.new(|cx| RemoteView::new(s, window, cx)))
            } else {
                let s = session.clone();
                Page::Forward(cx.new(|cx| PortForward::new(s, window, cx)))
            };
            let this = cx.weak_entity();
            window.on_window_should_close(cx, move |window, cx| {
                this.update(cx, |this: &mut Self, cx| this.closing(window, cx)).ok();
                true
            });
            // The desktop's file-transfer window only hides when closed, so it would keep the
            // process alive, and the main window would take this peer for still connected.
            let main = window.window_handle().window_id();
            cx.on_window_closed(move |cx, closed| {
                if closed == main || cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.spawn_in(window, async move |this, cx| {
                while let Some(event) = rx.recv().await {
                    if this
                        .update_in(cx, |this, window, cx| this.handle(event, window, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
            cx.spawn_in(window, async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let alive = this.update_in(cx, |this, window, cx| {
                    let dark = is_dark();
                    if dark != this.dark {
                        this.dark = dark;
                        apply_theme(dark, Some(window), cx);
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            })
            .detach();
            let this = Self {
                session,
                page,
                dark,
                title,
                last_msgbox: String::new(),
                reconnect_timeout: Duration::from_secs(1),
                retry_epoch: 0,
            };
            if !this.session.is_port_forward() {
                this.connecting();
            }
            this.session.reconnect(false);
            this
        })
    }

    fn connecting(&self) {
        self.session.msgbox(
            "connecting",
            "Connecting...",
            "Connection in progress. Please wait.",
            "",
        );
    }

    fn handle(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Msgbox {
                kind,
                title,
                text,
                link,
                retry,
            } => self.msgbox_retry(kind, title, text, link, retry, window, cx),
            Event::CancelMsgbox(tag) => {
                if tag == self.last_msgbox {
                    window.close_all_dialogs(cx);
                }
            }
            Event::LoggedIn => {
                if self.session.is_port_forward() {
                    window.minimize_window();
                }
            }
            Event::Files(event) => match &self.page {
                Page::Files(files) => files.update(cx, |files, cx| files.handle(event, window, cx)),
                Page::Remote(remote) => {
                    // The desktop's own file-transfer window, if it is open.
                    if let Some((handle, files)) = remote.read(cx).files_window() {
                        handle
                            .update(cx, |_, window, cx| {
                                files.update(cx, |files, cx| files.handle(event, window, cx))
                            })
                            .ok();
                    }
                }
                Page::Forward(_) => {}
            },
            Event::Remote(event) => {
                if let Page::Remote(remote) = &self.page {
                    remote.update(cx, |remote, cx| remote.handle(event, window, cx));
                }
            }
        }
    }

    /// `handler.msgbox_retry` in src/ui/common.tis.
    #[allow(clippy::too_many_arguments)]
    fn msgbox_retry(
        &mut self,
        kind: String,
        title: String,
        text: String,
        link: String,
        retry: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.retry_epoch += 1;
        self.msgbox(kind, title, text, link, retry, window, cx);
        if !retry {
            self.reconnect_timeout = Duration::from_secs(1);
            return;
        }
        let (delay, epoch) = (self.reconnect_timeout, self.retry_epoch);
        self.reconnect_timeout *= 2;
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update(cx, |this, _| {
                if this.retry_epoch == epoch {
                    this.retry_connect();
                }
            })
            .ok();
        })
        .detach();
    }

    fn retry_connect(&mut self) {
        self.retry_epoch += 1;
        if !self.session.is_port_forward() {
            self.connecting();
        }
        self.session.reconnect(false);
    }

    /// `msgbox` in src/ui/common.tis and `MsgboxComponent` in src/ui/msgbox.tis.
    #[allow(clippy::too_many_arguments)]
    fn msgbox(
        &mut self,
        mut kind: String,
        title: String,
        mut text: String,
        link: String,
        retry: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.close_all_dialogs(cx);
        self.last_msgbox = format!("{kind}-{title}-{text}-{link}");
        if kind.is_empty() {
            return;
        }
        if kind == "re-input-password" {
            kind = "input-password".to_owned();
        }
        let port_forward = self.session.is_port_forward();
        if port_forward && self.session.is_rdp() && kind.contains("error") {
            if text.starts_with("Failed to access remote") {
                text = "rdp-unreachable-tip".to_owned();
            }
            window.activate_window();
        }
        let this = cx.weak_entity();
        let session = self.session.clone();
        let close_window: Rc<dyn Fn(&mut Window, &mut App)> = {
            let this = this.clone();
            Rc::new(move |window, cx| {
                this.update(cx, |this, cx| this.closing(window, cx)).ok();
                window.remove_window();
            })
        };
        let password = (kind == "input-password")
            .then(|| cx.new(|cx| InputState::new(window, cx).masked(true)));
        let code = (kind == "input-2fa").then(|| cx.new(|cx| InputState::new(window, cx)));
        let remember = Rc::new(RefCell::new(session.get_remember()));
        let trust = Rc::new(RefCell::new(false));

        let has_cancel = !kind.contains("error") && !kind.contains("nocancel") && kind != "restarting";
        let has_ok = kind != "connecting" && kind != "success" && !kind.contains("nook");
        let insecure = kind.contains("insecure-connection");
        let has_close = kind.contains("hasclose");

        // What OK does; false keeps the box open.
        let submit: Rc<dyn Fn(&mut Window, &mut App) -> bool> = {
            let (kind, session, password, code) =
                (kind.clone(), session.clone(), password.clone(), code.clone());
            let (remember, trust, this) = (remember.clone(), trust.clone(), this.clone());
            let close_window = close_window.clone();
            Rc::new(move |window, cx| {
                if kind == "error" && retry {
                    this.update(cx, |this, _| this.retry_connect()).ok();
                    return false;
                }
                if let Some(password) = &password {
                    let value = password.read(cx).value().trim().to_owned();
                    if value.is_empty() {
                        return false;
                    }
                    session.login(String::new(), String::new(), value, *remember.borrow());
                    if !port_forward {
                        session.msgbox("connecting", "Connecting...", "Logging in...", "");
                    }
                    return true;
                }
                if let Some(code) = &code {
                    let value = code.read(cx).value().trim().to_owned();
                    if value.is_empty() {
                        return false;
                    }
                    session.send2fa(value, *trust.borrow());
                    session.msgbox("connecting", "Connecting...", "Logging in...", "");
                    return true;
                }
                if insecure {
                    session.continue_insecure_connection(true);
                    return true;
                }
                if !kind.contains("custom") && !port_forward {
                    close_window(window, cx);
                }
                true
            })
        };
        // What Cancel, Esc and the close button do.
        let cancel: Rc<dyn Fn(&mut Window, &mut App)> = {
            let (kind, session) = (kind.clone(), session.clone());
            let close_window = close_window.clone();
            Rc::new(move |window, cx| {
                if insecure {
                    session.continue_insecure_connection(false);
                    close_window(window, cx);
                } else if kind.contains("input-password")
                    || kind.contains("input-2fa")
                    || kind == "wait-remote-accept-nook"
                    || (!kind.contains("custom") && !port_forward)
                {
                    close_window(window, cx);
                }
            })
        };

        let content_text = translate_text(&text);
        let accent = if kind.contains("error") {
            Palette::get(self.dark).danger
        } else {
            Palette::get(self.dark).accent
        };
        let enable_trusted = session.get_enable_trusted_devices();
        let remote = match &self.page {
            Page::Remote(remote) if kind == "error" => Some(remote.downgrade()),
            _ => None,
        };
        let focus = password.clone().or_else(|| code.clone());
        window.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.text_size(px(14.));
            let mut body = v_flex().gap_3().py_2();
            if let Some(password) = &password {
                let remember = remember.clone();
                let checked = *remember.borrow();
                body = body
                    .child(translate("Please enter your password"))
                    .child(Input::new(password).mask_toggle())
                    .child(
                        Checkbox::new("remember")
                            .label(translate("Remember password"))
                            .checked(checked)
                            .on_click(move |on, window, _| {
                                *remember.borrow_mut() = *on;
                                window.refresh();
                            }),
                    );
            } else if let Some(code) = &code {
                body = body.child(translate("enter-2fa-title")).child(Input::new(code));
                if enable_trusted {
                    let trust = trust.clone();
                    let checked = *trust.borrow();
                    body = body.child(
                        Checkbox::new("trust")
                            .label(translate("Trust this device"))
                            .checked(checked)
                            .on_click(move |on, window, _| {
                                *trust.borrow_mut() = *on;
                                window.refresh();
                            }),
                    );
                }
            } else {
                body = body.child(
                    h_flex()
                        .gap_3()
                        .when(kind == "connecting", |this| this.child(Spinner::new()))
                        .child(div().flex_1().child(content_text.clone())),
                );
            }
            let mut buttons = h_flex().w_full().justify_end().gap_2();
            if let Some(remote) = remote.clone() {
                buttons = buttons.child(
                    Button::new("export-failed-connection")
                        .outline()
                        .label("导出连接诊断")
                        .on_click(move |_, _, cx| {
                            remote.update(cx, |r, cx| r.export_diagnostics(true, cx)).ok();
                        }),
                );
            }
            if insecure && has_ok {
                let submit = submit.clone();
                buttons = buttons.child(
                    Button::new("continue")
                        .outline()
                        .label(translate("Continue"))
                        .on_click(move |_, window, cx| {
                            if submit(window, cx) {
                                window.close_dialog(cx);
                            }
                        }),
                );
            }
            if has_cancel || retry {
                let cancel = cancel.clone();
                buttons = buttons.child(
                    Button::new("cancel")
                        .outline()
                        .label(translate(if retry { "OK" } else { "Cancel" }))
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            cancel(window, cx);
                        }),
                );
            }
            if !insecure && (has_ok || retry) {
                let submit = submit.clone();
                buttons = buttons.child(
                    Button::new("submit")
                        .primary()
                        .label(translate(if retry { "Retry" } else { "OK" }))
                        .on_click(move |_, window, cx| {
                            if submit(window, cx) {
                                window.close_dialog(cx);
                            }
                        }),
                );
            }
            if !link.is_empty() {
                let link = link.clone();
                buttons = buttons.child(
                    Button::new("link")
                        .outline()
                        .label(translate("JumpLink"))
                        .on_click(move |_, _, cx| {
                            if link.starts_with("http") {
                                cx.open_url(&link);
                            }
                        }),
                );
            }
            if has_close {
                let cancel = cancel.clone();
                buttons = buttons.child(
                    Button::new("close")
                        .outline()
                        .label(translate(if insecure { "Disconnect" } else { "Close" }))
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            cancel(window, cx);
                        }),
                );
            }
            let (submit, cancel) = (submit.clone(), cancel.clone());
            dialog
                .title(div().text_color(accent).child(translate(&title)))
                .w(px(460.))
                .overlay_closable(false)
                .close_button(has_cancel || retry || has_close)
                .child(body.text_color(cx.theme().foreground))
                .footer(buttons)
                .on_ok(move |_, window, cx| {
                    if insecure || !(has_ok || retry) {
                        return false;
                    }
                    submit(window, cx)
                })
                .on_cancel(move |_, window, cx| {
                    if !(has_cancel || retry || has_close) {
                        return false;
                    }
                    cancel(window, cx);
                    true
                })
        });
        if let Some(input) = focus {
            input.update(cx, |state, cx| state.focus(window, cx));
        }
    }

    /// `self.closing` in src/ui/remote.tis: remember the window size and, for file
    /// transfer, the folders, then end the session.
    fn closing(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Page::Remote(remote) = &self.page {
            remote.update(cx, |remote, _| remote.closing(window));
            self.session.close();
            return;
        }
        let mut close_state = Vec::new();
        if let Page::Files(files) = &self.page {
            close_state = files.read(cx).close_state();
        }
        let bounds = window.window_bounds().get_bounds();
        let size = (
            f32::from(bounds.origin.x) as i32,
            f32::from(bounds.origin.y) as i32,
            f32::from(bounds.size.width) as i32,
            f32::from(bounds.size.height) as i32,
        );
        let mut config = self.session.load_config();
        let mut changed = false;
        {
            let lc = self.session.lc.read().unwrap();
            for (key, mut value) in close_state {
                if key == "remote_dir" {
                    value = lc.get_all_remote_dir(value);
                }
                let saved = config.options.get(key).cloned().unwrap_or_default();
                if saved != value {
                    changed = true;
                    if value.is_empty() {
                        config.options.remove(key);
                    } else {
                        config.options.insert(key.to_owned(), value);
                    }
                }
            }
        }
        let slot = if self.session.is_file_transfer() {
            &mut config.size_ft
        } else {
            &mut config.size_pf
        };
        if *slot != size {
            *slot = size;
            changed = true;
        }
        if changed {
            self.session.lc.write().unwrap().save_config(config);
        }
        self.session.close();
    }
}

impl Render for SessionWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(self.dark);
        let page = match &self.page {
            // The remote page draws its own title bar, with the toolbar in it.
            Page::Remote(remote) => {
                return v_flex()
                    .size_full()
                    .text_color(p.text)
                    .font_family(cx.theme().font_family.clone())
                    .text_size(px(14.))
                    .child(remote.clone());
            }
            Page::Files(files) => files.clone().into_any_element(),
            Page::Forward(forward) => forward.clone().into_any_element(),
        };
        v_flex()
            .size_full()
            .bg(p.gray_bg)
            .text_color(p.text)
            .font_family(cx.theme().font_family.clone())
            .text_size(px(14.))
            .child(
                TitleBar::new().bg(p.bg).border_color(p.border).child(
                    h_flex()
                        .gap_2()
                        .child(
                            img(ImageSource::Image(Arc::new(Image::from_bytes(
                                ImageFormat::Png,
                                ICON_PNG.to_vec(),
                            ))))
                            .size(px(16.)),
                        )
                        .child(self.title.clone()),
                ),
            )
            .child(div().flex_1().min_h_0().child(page))
    }
}

/// `translate_text` in src/ui/msgbox.tis.
fn translate_text(text: &str) -> String {
    if text.starts_with("Failed") && text.contains(": ") {
        return text.split(": ").map(translate).collect::<Vec<_>>().join(": ");
    }
    match text.split_once(' ') {
        Some((first, rest)) if first.ends_with("_tip") => {
            format!("{} {}", translate(first), translate(rest))
        }
        _ => translate(text),
    }
}

#[cfg(all(test, windows, feature = "personal-lite"))]
mod tests {
    // Not `use super::*`: GPUI's prelude has a `test` macro of its own.
    use super::{
        read_personal_transfer_token, waits_for_personal_transfer_approval,
        PERSONAL_TRANSFER_APPROVAL_ARG,
    };

    #[test]
    fn click_approved_file_transfer_waits_for_the_peer() {
        let approval_args = || [PERSONAL_TRANSFER_APPROVAL_ARG.into()];
        assert!(waits_for_personal_transfer_approval("input-password", approval_args()));
        assert!(waits_for_personal_transfer_approval("re-input-password", approval_args()));
        assert!(!waits_for_personal_transfer_approval("input-password", []));
        assert!(!waits_for_personal_transfer_approval("error", approval_args()));
    }

    #[test]
    fn file_transfer_uses_the_live_desktop_login() -> hbb_common::ResultType<()> {
        let peer = "127.0.0.1:1";
        let desktop_login = r#"{"password":[1,2,3],"password_source":"Undefined","session_id":42}"#;
        let mut transfer = crate::client::LoginConfigHandler::default();
        transfer.initialize(
            peer.to_owned(),
            hbb_common::rendezvous_proto::ConnType::FILE_TRANSFER,
            None,
            false,
            None,
            None,
            Some(read_personal_transfer_token(desktop_login.as_bytes())?),
        );
        assert_eq!(transfer.get_conn_token().as_deref(), Some(desktop_login));
        Ok(())
    }
}
