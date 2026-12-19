//! The incoming-connection window (`--cm`), drawn with GPUI: the personal card of
//! src/ui/cm.tis (`renderPersonal`), with the same accept / dismiss / elevate / disconnect
//! flow and the same guard against clicks injected by the controlling side.

use std::time::{Duration, Instant};

use hbb_common::{
    get_time,
    tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender},
};
use ui_gpui::gpui_kit::{
    self,
    component::{
        button::{Button, ButtonVariants as _},
        h_flex, v_flex, window_corner_radii, ActiveTheme as _, Icon, IconName, Sizable as _, TitleBar,
        TITLE_BAR_HEIGHT,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{apply_theme, hide_window, is_dark, show_window, translate, Palette, APP_NAME, ICON_PNG};
use crate::ui_cm_interface::{self as cm, Client, ConnectionManager, InvokeUiCM};

const WINDOW_W: f32 = 320.;
const WINDOW_H: f32 = 190.;
const EDGE: f32 = 12.;
/// A click counts as the local user's only when the peer sent no click this recently.
const CLICK_GUARD_MS: i64 = 120;

enum Event {
    Add(Box<Client>),
    Remove { id: i32, close: bool },
    Message(i32),
    ShowElevation(bool),
    #[cfg(feature = "personal-lite")]
    PrivacyScreen { id: i32, on: bool },
    Theme,
    Quit,
}

#[derive(Clone)]
struct Handler(UnboundedSender<Event>);

impl Handler {
    fn send(&self, event: Event) {
        // The receiver only goes away when the window has closed and the process is exiting.
        self.0.send(event).ok();
    }
}

impl InvokeUiCM for Handler {
    fn add_connection(&self, client: &Client) {
        self.send(Event::Add(Box::new(client.clone())));
    }

    fn remove_connection(&self, id: i32, close: bool) {
        self.send(Event::Remove { id, close });
        if cm::get_clients_length() == 0 {
            #[cfg(windows)]
            crate::platform::quit_gui();
            self.send(Event::Quit);
        }
    }

    fn new_message(&self, id: i32, _text: String) {
        self.send(Event::Message(id));
    }

    fn change_theme(&self, _dark: String) {
        self.send(Event::Theme);
    }

    fn change_language(&self) {}

    fn show_elevation(&self, show: bool) {
        self.send(Event::ShowElevation(show));
    }

    fn update_voice_call_state(&self, _client: &Client) {}

    fn file_transfer_log(&self, _action: &str, _log: &str) {}

    #[cfg(feature = "personal-lite")]
    fn update_privacy_screen(&self, id: i32, on: bool) {
        self.send(Event::PrivacyScreen { id, on });
    }
}

pub fn run_cm_window() {
    #[cfg(target_os = "linux")]
    std::thread::spawn(crate::ipc::start_pa);
    let (tx, rx) = unbounded_channel();
    let manager = ConnectionManager {
        ui_handler: Handler(tx),
    };
    std::thread::spawn(move || cm::start_ipc(manager));
    let hidden = crate::ipc::get_config("hide_cm")
        .ok()
        .flatten()
        .unwrap_or_default()
        == "true";
    let app = gpui_kit::application();
    #[cfg(target_os = "linux")]
    let app = prefer_x11(app);
    app.with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let options = window_options(hidden, cx);
            let opening = gpui_kit::open_window(options, cx, move |window, cx| {
                CmWindow::new(rx, hidden, window, cx)
            });
            super::quit_unless_opened(opening, false, cx);
        });
}

fn window_options(hidden: bool, cx: &mut App) -> WindowOptions {
    let size = size(px(WINDOW_W), px(WINDOW_H));
    let bounds = match cx.primary_display() {
        Some(display) => {
            let area = display.visible_bounds();
            let origin = point(
                area.right() - size.width - px(EDGE),
                area.bottom() - size.height - px(EDGE),
            );
            WindowBounds::Windowed(Bounds::new(origin, size))
        }
        None => WindowBounds::centered(None, size, cx),
    };
    WindowOptions {
        window_bounds: Some(bounds),
        window_min_size: Some(size),
        is_resizable: false,
        show: !hidden,
        focus: !hidden,
        // The dock lists the window under the installed desktop entry only when its class
        // matches that entry's `StartupWMClass`; otherwise a minimized popup can't be found.
        app_id: Some(if cfg!(target_os = "linux") { "rustdesk" } else { APP_NAME }.to_owned()),
        // Under XWayland, Mutter would add its own title bar above ours.
        #[cfg(target_os = "linux")]
        window_decorations: Some(WindowDecorations::Client),
        ..TitleBar::window_options()
    }
}

struct Conn {
    client: Client,
    authorized_at: Instant,
    ended_at: Option<Instant>,
    privacy_screen: bool,
}

impl Conn {
    fn new(client: Client) -> Self {
        Self {
            client,
            authorized_at: Instant::now(),
            ended_at: None,
            privacy_screen: false,
        }
    }

    fn elapsed(&self) -> String {
        let end = self.ended_at.unwrap_or_else(Instant::now);
        let seconds = end.duration_since(self.authorized_at).as_secs();
        let (days, hours) = (seconds / 86400, seconds / 3600 % 24);
        let out = format!("{hours:02}:{:02}:{:02}", seconds % 3600 / 60, seconds % 60);
        match days {
            0 => out,
            1 => format!("1 day {out}"),
            n => format!("{n} days {out}"),
        }
    }
}

struct CmWindow {
    conns: Vec<Conn>,
    cur: usize,
    hidden: bool,
    dark: bool,
    show_elevation: bool,
    show_accept: bool,
    started: Instant,
}

impl CmWindow {
    fn new(
        mut rx: UnboundedReceiver<Event>,
        hidden: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let dark = is_dark();
        apply_theme(dark, Some(window), cx);
        window.set_window_title(APP_NAME);
        cx.new(|cx| {
            let this = cx.weak_entity();
            window.on_window_should_close(cx, move |window, cx| {
                this.update(cx, |this: &mut Self, cx| this.should_close(window, cx))
                    .unwrap_or(true)
            });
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
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update_in(cx, |this, window, cx| this.tick(window, cx)).is_err() {
                    break;
                }
            })
            .detach();
            #[cfg(target_os = "linux")]
            if !hidden {
                move_to_corner(window, cx);
            }
            Self {
                conns: Vec::new(),
                cur: 0,
                hidden,
                dark,
                show_elevation: false,
                show_accept: show_accept(),
                started: Instant::now(),
            }
        })
    }

    fn handle(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Add(client) => self.add(*client, window, cx),
            Event::Remove { id, close } => {
                let Some(i) = self.conns.iter().position(|c| c.client.id == id) else {
                    return;
                };
                if close {
                    self.conns.remove(i);
                    if self.cur >= i && self.cur > 0 {
                        self.cur -= 1;
                    }
                } else {
                    let conn = &mut self.conns[i];
                    conn.client.disconnected = true;
                    conn.ended_at.get_or_insert_with(Instant::now);
                }
            }
            Event::Message(id) => {
                if let Some(i) = self.conns.iter().position(|c| c.client.id == id) {
                    self.cur = i;
                    self.bring_to_top(window);
                }
            }
            Event::ShowElevation(show) => self.show_elevation = show,
            #[cfg(feature = "personal-lite")]
            Event::PrivacyScreen { id, on } => {
                if let Some(conn) = self.conns.iter_mut().find(|c| c.client.id == id) {
                    conn.privacy_screen = on;
                }
            }
            Event::Theme => self.set_dark(is_dark(), window, cx),
            Event::Quit => cx.quit(),
        }
        cx.notify();
    }

    /// `handler.addConnection` in src/ui/cm.tis.
    fn add(&mut self, client: Client, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(conn) = self.conns.iter_mut().find(|c| c.client.id == client.id) {
            let newly_authorized = client.authorized && !conn.client.authorized;
            if newly_authorized {
                conn.authorized_at = Instant::now();
            }
            conn.client.authorized = client.authorized;
            conn.client.privacy_mode = client.privacy_mode;
            if newly_authorized {
                self.minimize_after(Duration::from_secs(3), window, cx);
            }
            return;
        }
        let authorized = client.authorized;
        let replaced = self
            .conns
            .iter()
            .position(|c| c.client.disconnected && c.client.peer_id == client.peer_id);
        let conn = Conn::new(client);
        match replaced {
            Some(i) => {
                self.conns[i] = conn;
                self.cur = i;
            }
            None => {
                self.conns.push(conn);
                self.cur = self.conns.len() - 1;
            }
        }
        self.bring_to_top(window);
        if authorized {
            self.minimize_after(Duration::from_secs(3), window, cx);
        }
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let show_accept = show_accept();
        let dark = is_dark();
        if dark != self.dark {
            self.set_dark(dark, window, cx);
        }
        let ticking = self
            .shown()
            .and_then(|i| self.conns.get(i))
            .is_some_and(|c| c.client.authorized && !c.client.disconnected);
        if show_accept != self.show_accept || ticking {
            self.show_accept = show_accept;
            cx.notify();
        }
    }

    fn set_dark(&mut self, dark: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.dark = dark;
        apply_theme(dark, Some(window), cx);
        cx.notify();
    }

    fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.conns.is_empty() && self.started.elapsed() > Duration::from_secs(30) {
            return true;
        }
        if !self.conns.is_empty() {
            return self.close_all(cx);
        }
        hide_window(window);
        false
    }

    /// Closing the window ends every session, as 断开连接 does. The process quits once the
    /// last one is gone, or right away when every card already shows a closed session.
    fn close_all(&mut self, cx: &mut Context<Self>) -> bool {
        let live: Vec<i32> = self
            .conns
            .iter()
            .filter(|c| !c.client.disconnected)
            .map(|c| c.client.id)
            .collect();
        if live.is_empty() {
            for conn in self.conns.drain(..) {
                cm::remove(conn.client.id);
            }
            #[cfg(windows)]
            crate::platform::quit_gui();
            cx.quit();
            return true;
        }
        live.into_iter().for_each(cm::close);
        false
    }

    /// One tab stands for one peer, whose remote control and file transfer arrive as separate
    /// connections. It shows the connection that still waits for an answer, else the first live one.
    fn shown(&self) -> Option<usize> {
        let peer = &self.conns.get(self.cur)?.client.peer_id;
        let of_peer = || self.conns.iter().enumerate().filter(|(_, c)| c.client.peer_id == *peer);
        of_peer()
            .find(|(_, c)| !c.client.authorized && !c.client.disconnected)
            .or_else(|| of_peer().find(|(_, c)| !c.client.disconnected))
            .map(|(i, _)| i)
            .or(Some(self.cur))
    }

    fn bring_to_top(&self, window: &mut Window) {
        if self.hidden {
            return;
        }
        show_window(window);
        window.activate_window();
    }

    fn minimize_after(&self, delay: Duration, window: &mut Window, cx: &mut Context<Self>) {
        if self.hidden {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(delay).await;
            this.update_in(cx, |this, window, _| {
                // Another peer may have asked for access meanwhile; minimizing would hide that.
                let waiting = |c: &Conn| !c.client.authorized && !c.client.disconnected;
                if !this.conns.iter().any(waiting) {
                    window.minimize_window();
                }
            })
            .ok();
        })
        .detach();
    }

    /// `checkClickTime` in src/ui/cm.tis: the action runs only if the controlling side
    /// sent no mouse click around the time of this one, so the peer cannot accept itself.
    fn guarded(
        &self,
        id: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let clicked = get_time();
        cm::check_click_time(id);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(CLICK_GUARD_MS as u64))
                .await;
            if clicked - cm::get_click_time() > CLICK_GUARD_MS {
                this.update_in(cx, |this, window, cx| {
                    action(this, window, cx);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn accept(&mut self, id: i32, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(conn) = self.conns.iter_mut().find(|c| c.client.id == id) {
            conn.client.authorized = true;
            conn.authorized_at = Instant::now();
        }
        cm::authorize(id);
        self.minimize_after(Duration::from_millis(30), window, cx);
    }

    fn elevate(&mut self, id: i32, window: &mut Window, cx: &mut Context<Self>) {
        self.show_elevation = false;
        cm::elevate_portable(id);
        self.minimize_after(Duration::from_millis(30), window, cx);
    }

    fn remove_closed(&mut self, id: i32, cx: &mut Context<Self>) {
        let Some(peer) = self.conns.iter().find(|c| c.client.id == id).map(|c| c.client.peer_id.clone()) else {
            return;
        };
        self.conns.retain(|c| {
            let keep = c.client.peer_id != peer;
            if !keep {
                cm::remove(c.client.id);
            }
            keep
        });
        if self.conns.is_empty() {
            #[cfg(windows)]
            crate::platform::quit_gui();
            cx.quit();
            return;
        }
        self.cur = self.cur.saturating_sub(1).min(self.conns.len() - 1);
    }

    fn render_tabs(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .id("cm-tabs")
            .flex_1()
            .min_w_0()
            .gap_1()
            .overflow_x_scroll()
            .children(self.conns.iter().enumerate().filter(|(i, conn)| {
                !self.conns[..*i].iter().any(|c| c.client.peer_id == conn.client.peer_id)
            }).map(|(i, conn)| {
                let active = self.conns.get(self.cur).is_some_and(|c| c.client.peer_id == conn.client.peer_id);
                let id = conn.client.id;
                div()
                    .id(("cm-tab", i))
                    .occlude()
                    .flex_shrink_0()
                    .max_w(px(96.))
                    .px_2()
                    .py_0p5()
                    .rounded(px(6.))
                    .truncate()
                    .text_size(px(13.))
                    .text_color(if active { p.text } else { p.light_text })
                    .when(active, |this| this.bg(p.gray_bg))
                    .when(!active, |this| this.cursor_pointer().hover(|s| s.bg(p.soft)))
                    .child(display_name(&conn.client))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if !active {
                            this.guarded(id, window, cx, move |this, _, _| this.cur = i);
                        }
                    }))
            }))
    }

    /// Minimize and close only: the popup has a fixed size.
    fn render_controls(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        // GPUI keeps the last pointer position after the pointer leaves the window, so a
        // button on the window's edge would stay lit; hover is drawn only while it is inside.
        let hovered = window.is_window_hovered();
        let control = |id: &'static str, icon: IconName, bg: Hsla, fg: Hsla| {
            div()
                .id(id)
                .occlude()
                .w(TITLE_BAR_HEIGHT)
                .h_full()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .text_color(p.light_text)
                .when(hovered, |this| this.hover(move |s| s.bg(bg).text_color(fg)))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(Icon::new(icon).small())
        };
        let theme = cx.theme();
        let (hover, danger, danger_fg) = (theme.secondary_hover, theme.danger, theme.danger_foreground);
        h_flex()
            .h_full()
            .flex_shrink_0()
            .child(
                control("cm-minimize", IconName::WindowMinimize, hover, p.text)
                    .on_click(|_, window, _| window.minimize_window()),
            )
            .child(
                control("cm-close", IconName::WindowClose, danger, danger_fg)
                    .rounded_tr(window_corner_radii(window, cx).top_right)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_all(cx);
                    })),
            )
    }

    fn render_card(&self, conn: &Conn, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let c = &conn.client;
        let (auth, disconnected, id) = (c.authorized, c.disconnected, c.id);
        let can_elevate = cm::can_elevate()
            && self.show_elevation
            && !c.is_file_transfer
            && !c.is_view_camera
            && !c.is_terminal
            && c.port_forward.is_empty();
        let (status, color) = if disconnected {
            (translate("Disconnected"), p.light_text)
        } else if auth {
            (translate("Connected"), p.positive)
        } else {
            ("请求控制本机".to_owned(), p.accent)
        };
        let peer_live: Vec<&Client> = self
            .conns
            .iter()
            .map(|o| &o.client)
            .filter(|o| o.peer_id == c.peer_id && !o.disconnected)
            .collect();
        let file_transfer = c.is_file_transfer || peer_live.iter().any(|o| o.is_file_transfer);
        let privacy_screen = self
            .conns
            .iter()
            .any(|o| o.privacy_screen && o.client.peer_id == c.peer_id && !o.client.disconnected);
        let live_ids: Vec<i32> = peer_live.iter().map(|o| o.id).collect();
        let name = display_name(c);
        let initial = name.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default();
        let mut actions: Vec<AnyElement> = Vec::new();
        if !auth && !disconnected && self.show_accept {
            actions.push(
                Button::new("accept")
                    .primary()
                    .flex_1()
                    .label("允许")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.guarded(id, window, cx, move |this, window, cx| this.accept(id, window, cx))
                    }))
                    .into_any_element(),
            );
        }
        if !auth && !disconnected {
            actions.push(
                Button::new("dismiss")
                    .outline()
                    .flex_1()
                    .label(translate("Dismiss"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.guarded(id, window, cx, move |_, _, _| cm::close(id))
                    }))
                    .into_any_element(),
            );
        }
        if auth && !disconnected && can_elevate {
            actions.push(
                Button::new("elevate")
                    .outline()
                    .flex_1()
                    .label("提升权限")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.guarded(id, window, cx, move |this, window, cx| this.elevate(id, window, cx))
                    }))
                    .into_any_element(),
            );
        }
        if auth && !disconnected {
            actions.push(
                Button::new("disconnect")
                    .danger()
                    .flex_1()
                    .label(translate("Disconnect"))
                    // Unguarded: a click the controlling side injects only ends its own session.
                    .on_click(move |_, _, _| live_ids.iter().copied().for_each(cm::close))
                    .into_any_element(),
            );
        }
        if disconnected {
            actions.push(
                Button::new("close")
                    .primary()
                    .flex_1()
                    .label(translate("Close"))
                    .on_click(cx.listener(move |this, _, _, cx| this.remove_closed(id, cx)))
                    .into_any_element(),
            );
        }
        v_flex()
            .size_full()
            .p_4()
            .gap_2()
            .child(
                h_flex()
                    .flex_1()
                    .gap_4()
                    .child(
                        div()
                            .size(px(44.))
                            .flex_shrink_0()
                            .rounded(px(12.))
                            .bg(p.soft)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .child(initial),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(p.lighter_text)
                                    .font_features(super::tabular_nums())
                                    .child(c.peer_id.clone()),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .text_size(px(13.))
                                    .text_color(color)
                                    .child(status)
                                    .when(auth && !disconnected, |this| {
                                        this.child(div().font_features(super::tabular_nums()).child(conn.elapsed()))
                                    })
                                    .when(file_transfer, |this| {
                                        this.child(format!("· {}", translate("Transfer file")))
                                    })
                                    .when(privacy_screen, |this| this.child("· 隐私屏")),
                            ),
                    ),
            )
            .child(h_flex().gap_2().children(actions))
    }
}

impl Render for CmWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(self.dark);
        let body = match self.shown().and_then(|i| self.conns.get(i)) {
            Some(conn) => self.render_card(conn, &p, cx).into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.light_text)
                .child(translate("Waiting for new connection ..."))
                .into_any_element(),
        };
        let title_bar = TitleBar::new()
            .window_controls(false)
            .bg(p.bg)
            .border_color(p.border)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(
                        img(ImageSource::Image(std::sync::Arc::new(Image::from_bytes(
                            ImageFormat::Png,
                            ICON_PNG.to_vec(),
                        ))))
                        .size(px(16.))
                        .flex_shrink_0(),
                    )
                    .child(self.render_tabs(&p, cx)),
            )
            .child(self.render_controls(&p, window, cx));
        v_flex()
            .size_full()
            .bg(p.bg)
            .text_color(p.text)
            .font_family(cx.theme().font_family.clone())
            .text_size(px(14.))
            .child(title_bar)
            .child(div().flex_1().min_h_0().child(body))
    }
}

fn display_name(client: &Client) -> String {
    if client.name.is_empty() {
        "NA".to_owned()
    } else {
        client.name.clone()
    }
}

fn show_accept() -> bool {
    crate::ui_interface::get_option("approve-mode") != "password"
}

/// GNOME places Wayland windows itself and ignores the corner this popup asks for, so it
/// runs under XWayland when the session has one that answers.
#[cfg(target_os = "linux")]
fn prefer_x11(app: Application) -> Application {
    let env = GraphicalEnvironment::detect();
    if env.wayland_display.is_none() || env.x11_display.is_none() || x11rb::connect(None).is_err() {
        return app;
    }
    app.with_windowing(WindowingRequest::Windowed(GraphicalEnvironment {
        wayland_display: None,
        ..env
    }))
}

/// Mutter centers a new X11 window when it first shows it, which can land after the window is
/// mapped. GPUI also sends its size hints and map request later on its own connection, so the
/// position is set from another thread once the window is mapped, and set again for a short
/// while if Mutter's placement moves it away.
#[cfg(target_os = "linux")]
fn move_to_corner(window: &mut Window, cx: &mut App) {
    use ui_gpui::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let id = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
        Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
        _ => return,
    };
    let Some(display) = cx.primary_display() else {
        return;
    };
    let (area, scale) = (display.visible_bounds(), window.scale_factor());
    let corner = (
        (f32::from(area.right() - px(EDGE)) * scale) as i32,
        (f32::from(area.bottom() - px(EDGE)) * scale) as i32,
    );
    let content = ((WINDOW_W * scale) as i32, (WINDOW_H * scale) as i32);
    std::thread::spawn(move || {
        if let Err(err) = place_when_mapped(id, corner, content) {
            hbb_common::log::warn!("Failed to move the connection window to the corner: {err}");
        }
    });
}

/// `corner` is where the card's bottom-right goes; the X window around it also holds the
/// client-side shadow, split evenly on both sides.
#[cfg(target_os = "linux")]
fn place_when_mapped(id: u32, corner: (i32, i32), content: (i32, i32)) -> Result<(), Box<dyn std::error::Error>> {
    use x11rb::{
        connection::Connection as _,
        properties::{WmSizeHints, WmSizeHintsSpecification},
        protocol::{
            xproto::{ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt as _, EventMask, MapState},
            Event,
        },
    };
    let (conn, _) = x11rb::connect(None)?;
    conn.change_window_attributes(id, &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY))?
        .check()?;
    while conn.get_window_attributes(id)?.reply()?.map_state != MapState::VIEWABLE {
        if let Event::DestroyNotify(_) = conn.wait_for_event()? {
            return Ok(());
        }
    }
    let geometry = conn.get_geometry(id)?.reply()?;
    let x = corner.0 - (i32::from(geometry.width) + content.0) / 2;
    let y = corner.1 - (i32::from(geometry.height) + content.1) / 2;
    let mut hints = WmSizeHints::get_normal_hints(&conn, id)?.reply()?;
    hints.position = Some((WmSizeHintsSpecification::ProgramSpecified, x, y));
    hints.set_normal_hints(&conn, id)?;
    let settle = Instant::now() + Duration::from_secs(2);
    loop {
        let at = conn.translate_coordinates(id, geometry.root, 0, 0)?.reply()?;
        if (i32::from(at.dst_x), i32::from(at.dst_y)) != (x, y) {
            conn.configure_window(id, &ConfigureWindowAux::new().x(x).y(y))?;
            conn.flush()?;
        }
        if Instant::now() >= settle {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
