use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use hbb_common::config::LocalConfig;
use ui_gpui::gpui_kit::{
    component::{
        h_flex, v_flex,
        button::{Button, ButtonVariants as _},
        input::{InputEvent, InputState},
        ActiveTheme as _, TitleBar,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{apply_theme, format_id, icons, is_dark, path_icon, peers::PeerList, Palette, APP_NAME};
use crate::ui_interface::{self as ui, get_option};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Page {
    Home,
    Settings,
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Status {
    pub num: i32,
    pub key_confirmed: bool,
    pub id: String,
    pub service_stopped: bool,
    pub system_error: String,
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Passwords {
    pub temporary: String,
    pub method: String,
    pub length: String,
    pub approve_mode: String,
}

/// Surfaces that turn translucent over a background picture (`has-personal-background`).
#[derive(Clone, Copy)]
pub(crate) struct Surfaces {
    pub page: Hsla,
    pub card: Hsla,
    pub control: Hsla,
    pub lifted: Hsla,
    pub hover: Hsla,
    pub edge: Option<Hsla>,
}

pub(crate) struct MainWindow {
    pub page: Page,
    pub dark: bool,
    pub status: Status,
    pub passwords: Passwords,
    pub update: serde_json::Value,
    pub background: Option<Arc<Image>>,
    pub remote_id: Entity<InputState>,
    pub remote_pw: Entity<InputState>,
    pub show_pw: bool,
    pub copied: bool,
    pub peers: Entity<PeerList>,
    pub settings: super::settings::SettingsState,
    pub settings_scroll: ScrollHandle,
    pub settings_smooth: super::smooth_scroll::SmoothScroll,
    pub settings_advanced: bool,
    /// The page and theme last drawn, and when each last changed: both fade into place.
    shown: (Page, bool),
    page_since: Option<Instant>,
    theme_fade: Option<(Hsla, Instant)>,
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    pub fn new(window: &mut Window, cx: &mut App) -> Entity<Self> {
        let dark = is_dark();
        apply_theme(dark, Some(window), cx);
        window.set_window_title(APP_NAME);
        #[cfg(windows)]
        super::attach_native_window(window);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                crate::server::input_service::fix_key_down_timeout_at_exit();
                cx.quit();
            }
        })
        .detach();
        cx.new(|cx| {
            let remote_id = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("输入或粘贴地址")
                    .default_value(format_id(&LocalConfig::get_remote_id()))
            });
            let remote_pw = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("密码（可选）")
                    .masked(true)
            });
            let weak = cx.weak_entity();
            let peers = cx.new(|cx| PeerList::new(weak, window, cx));
            let subscriptions = vec![
                cx.subscribe_in(&remote_id, window, Self::on_remote_input),
                cx.subscribe_in(&remote_pw, window, Self::on_remote_input),
            ];
            let mut this = Self {
                page: Page::Home,
                dark,
                status: Status::default(),
                passwords: Passwords::default(),
                update: crate::personal::update::handle("startup")
                    .parse()
                    .unwrap_or_default(),
                background: load_background(),
                remote_id,
                remote_pw,
                show_pw: false,
                copied: false,
                peers,
                settings: Default::default(),
                settings_scroll: ScrollHandle::new(),
                settings_smooth: Default::default(),
                settings_advanced: false,
                shown: (Page::Home, dark),
                page_since: None,
                theme_fade: None,
                _subscriptions: subscriptions,
            };
            this.poll(window, cx);
            if LocalConfig::get_remote_id().is_empty() {
                this.remote_id.update(cx, |s, cx| s.focus(window, cx));
            }
            cx.spawn_in(window, async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this.update_in(cx, |this, window, cx| this.poll(window, cx)).is_err() {
                    break;
                }
            })
            .detach();
            this
        })
    }

    /// Once a second, as `checkConnectStatus` in src/ui/index.tis.
    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        ui::check_mouse_time();
        let s = ui::get_connect_status();
        let status = Status {
            num: s.status_num,
            key_confirmed: s.key_confirmed,
            id: if s.id.is_empty() { crate::ipc::get_id() } else { s.id },
            service_stopped: get_option("stop-service".to_owned()) == "Y",
            system_error: ui::get_error(),
        };
        let passwords = Passwords {
            temporary: ui::temporary_password(),
            method: get_option("verification-method".to_owned()),
            length: get_option("temporary-password-length".to_owned()),
            approve_mode: get_option("approve-mode".to_owned()),
        };
        let mut changed = status != self.status || passwords != self.passwords;
        self.status = status;
        self.passwords = passwords;
        changed |= self.poll_update(window, cx);
        let dark = is_dark();
        if dark != self.dark {
            self.set_dark(dark, window, cx);
            changed = true;
        }
        if ui::recent_sessions_updated() {
            self.peers.update(cx, |peers, cx| peers.reload(cx));
        }
        self.peers.update(cx, |peers, cx| peers.tick(cx));
        super::save_window_bounds(window);
        if changed {
            cx.notify();
        }
    }

    /// Also runs the daily check, for a window that stays open or in the tray for days.
    fn poll_update(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let before = self.update["update"]["state"].take();
        self.update = crate::personal::update::handle("startup")
            .parse()
            .unwrap_or_default();
        let info = &self.update["update"];
        match (before.as_str(), info["state"].as_str()) {
            (before, after) if before == after => return false,
            (_, Some("available")) => {
                let release = info["release"].clone();
                cx.defer_in(window, move |_, window, cx| {
                    super::reveal_window(window);
                    super::dialogs::update_available(window, cx, &release)
                });
            }
            // "available" too: a quick failure can fall between two polls.
            (Some("available" | "downloading" | "installing"), Some("error")) => {
                let text = info["message"].as_str().unwrap_or_default().to_owned();
                cx.defer_in(window, move |_, window, cx| {
                    super::dialogs::message(window, cx, "更新未完成", &text)
                });
            }
            _ => {}
        }
        true
    }

    pub fn set_dark(&mut self, dark: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.dark = dark;
        apply_theme(dark, Some(window), cx);
        #[cfg(windows)]
        crate::platform::windows::set_personal_title_bar(dark);
        cx.notify();
    }

    pub fn update_busy(&self) -> bool {
        matches!(
            self.update["update"]["state"].as_str(),
            Some("checking" | "downloading" | "installing")
        )
    }

    pub fn palette(&self) -> Palette {
        Palette::get(self.dark)
    }

    pub fn surfaces(&self) -> Surfaces {
        let p = self.palette();
        if self.background.is_none() {
            return Surfaces {
                page: p.gray_bg,
                card: p.bg,
                control: p.bg,
                lifted: p.menu_hover,
                hover: p.soft,
                edge: None,
            };
        }
        let rgba = |r, g, b, a| -> Hsla {
            Rgba {
                r: r as f32 / 255.,
                g: g as f32 / 255.,
                b: b as f32 / 255.,
                a,
            }
            .into()
        };
        if self.dark {
            Surfaces {
                page: rgba(12, 17, 26, 0.58),
                card: rgba(22, 26, 34, 0.49),
                control: rgba(50, 56, 68, 0.36),
                lifted: rgba(46, 56, 74, 0.55),
                hover: rgba(255, 255, 255, 0.06),
                edge: Some(rgba(255, 255, 255, 0.11)),
            }
        } else {
            Surfaces {
                page: rgba(235, 242, 252, 0.56),
                card: rgba(253, 254, 255, 0.58),
                control: rgba(248, 251, 255, 0.34),
                lifted: rgba(240, 246, 255, 0.60),
                hover: rgba(255, 255, 255, 0.40),
                edge: Some(rgba(255, 255, 255, 0.58)),
            }
        }
    }

    pub fn reload_background(&mut self, cx: &mut Context<Self>) {
        self.background = load_background();
        self.peers.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    fn on_remote_input(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::PressEnter { .. } => self.connect("connect", window, cx),
            InputEvent::Change if input == &self.remote_id => {
                let value = input.read(cx).value().to_string();
                let formatted = format_id(&value);
                // Only regroup while typing digits; an address keeps what was typed.
                if formatted != value && value.chars().all(|c| c.is_ascii_digit() || c == ' ') {
                    input.update(cx, |s, cx| s.set_value(formatted, window, cx));
                }
            }
            _ => {}
        }
    }

    pub fn set_remote(&mut self, id: &str, password: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = format_id(id);
        self.remote_id.update(cx, |s, cx| s.set_value(id, window, cx));
        let password = password.to_owned();
        self.remote_pw.update(cx, |s, cx| s.set_value(password, window, cx));
    }

    pub fn connect(&mut self, kind: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.remote_id.read(cx).value().to_string();
        let password = self.remote_pw.read(cx).value().to_string();
        self.connect_to(&id, kind, &password, window, cx);
    }

    /// `createNewConnect` in src/ui/index.tis.
    pub fn connect_to(&mut self, id: &str, kind: &str, password: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id: String = id.chars().filter(|c| !c.is_whitespace()).collect();
        let shown = format_id(&id);
        self.remote_id.update(cx, |s, cx| s.set_value(shown, window, cx));
        if id.is_empty() {
            self.remote_id.update(cx, |s, cx| s.focus(window, cx));
            return;
        }
        let target = ui::handle_relay_id(&id).to_owned();
        let force_relay = target != id;
        if target == crate::ipc::get_id() {
            super::dialogs::message(window, cx, "错误", "不能连接到本机");
            return;
        }
        LocalConfig::set_remote_id(&target);
        let started = if password.is_empty() {
            ui::new_remote(target, kind.to_owned(), force_relay)
        } else {
            ui::new_remote_with_password(target, kind.to_owned(), force_relay, password.to_owned())
        };
        if let Err(err) = started {
            super::dialogs::message(window, cx, "错误", &format!("无法启动远控窗口：{err}"));
        }
    }

    fn render_title_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let s = self.surfaces();
        let settings = self.page == Page::Settings;
        let info = &self.update["update"];
        let update_label = match info["state"].as_str() {
            Some("available") => info["release"]["version"]
                .as_str()
                .map(|v| format!("设置 · 发现新版本 {v}")),
            Some("downloading") => Some("设置 · 正在下载新版本…".to_owned()),
            Some("installing") => Some("设置 · 正在安装新版本…".to_owned()),
            _ => None,
        };
        // The title bar is a drag area: on Windows a press there starts a window move and the
        // button never sees its click, unless the control occludes the area beneath it.
        let left = if settings {
            h_flex()
                .child(
                    div().occlude().child(
                        Button::new("back")
                            .ghost()
                            .h(px(28.))
                            .icon(path_icon(icons::BACK))
                            .label("返回")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.page = Page::Home;
                                cx.notify();
                            })),
                    ),
                )
                .into_any_element()
        } else {
            h_flex()
                .gap_2()
                .child(
                    img(ImageSource::Image(Arc::new(Image::from_bytes(
                        ImageFormat::Png,
                        super::ICON_PNG.to_vec(),
                    ))))
                    .size(px(22.)),
                )
                .child(div().font_weight(FontWeight::SEMIBOLD).child(APP_NAME))
                .into_any_element()
        };
        TitleBar::new()
            .bg(s.card)
            .border_color(p.border)
            .child(
                h_flex()
                    .w_full()
                    .pr_2()
                    .justify_between()
                    .child(left)
                    .child(
                        // The window's top border covers the bar's first pixels, so its visible
                        // middle sits a little below the middle the bar lays out against.
                        h_flex()
                            .mt(px(1.5))
                            .gap_1()
                            .when(!settings, |this| {
                                this.child(
                                    div().occlude().child(
                                        Button::new("open-settings")
                                            .ghost()
                                            .h(px(28.))
                                            .icon(path_icon(icons::SETTINGS))
                                            .label(update_label.unwrap_or_else(|| super::translate("Settings")))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.settings = super::settings::SettingsState::load();
                                                this.page = Page::Settings;
                                                cx.notify();
                                            })),
                                    ),
                                )
                            })
                            .child(self.render_connect_status(cx)),
                    ),
            )
    }

    fn render_connect_status(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let st = &self.status;
        let (dot, text) = if st.service_stopped {
            (p.warning, super::translate("Service is not running"))
        } else {
            match st.num {
                -1 => (p.danger, "未就绪".to_owned()),
                0 => (p.warning, super::translate("connecting_status")),
                _ => (p.positive, super::translate("Ready")),
            }
        };
        let stopped = st.service_stopped;
        h_flex()
            .id("connect-status")
            .occlude()
            .gap_1p5()
            .px_2()
            .py_1()
            .rounded(px(8.))
            .text_size(px(13.))
            .text_color(p.light_text)
            .cursor_pointer()
            .hover(|s| s.bg(p.soft).text_color(p.accent))
            .child(div().size(px(8.)).rounded_full().bg(dot))
            .child(text)
            .when(stopped, |this| {
                this.child(
                    div()
                        .id("start-service")
                        .text_color(p.accent)
                        .child(super::translate("Start service"))
                        .on_click(|_, _, cx| {
                            ui::set_option("stop-service".to_owned(), String::new());
                            cx.stop_propagation();
                        }),
                )
            })
            .on_click(cx.listener(move |_, _, window, cx| {
                if !stopped {
                    super::dialogs::server_test(window, cx);
                }
            }))
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.clear_hover_on_leave(window, cx);
        let (page_t, fade) = self.transitions(window);
        let p = self.palette();
        let s = self.surfaces();
        let page = match self.page {
            Page::Home => self.render_home(window, cx).into_any_element(),
            Page::Settings => self.render_settings(window, cx).into_any_element(),
        };
        div()
            .size_full()
            .relative()
            .bg(p.gray_bg)
            .text_color(p.text)
            .font_family(cx.theme().font_family.clone())
            .text_size(px(14.))
            .when_some(self.background.clone(), |this, image| {
                this.child(
                    img(ImageSource::Image(image))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover),
                )
            })
            .child(
                v_flex()
                    .absolute()
                    .inset_0()
                    .bg(s.page)
                    .child(self.render_title_bar(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .relative()
                            .overflow_hidden()
                            .child(
                                div()
                                    .size_full()
                                    .relative()
                                    .left(px((1. - page_t) * PAGE_SLIDE * if self.page == Page::Settings { 1. } else { -1. }))
                                    .opacity(page_t)
                                    .child(page),
                            ),
                    ),
            )
            .when_some(fade, |this, color| this.child(div().absolute().inset_0().bg(color)))
    }
}

const PAGE_FADE: Duration = Duration::from_millis(260);
const PAGE_SLIDE: f32 = 32.;
const THEME_FADE: Duration = Duration::from_millis(380);

impl MainWindow {
    /// How far the page has come in (1 when settled), and the old theme's color still laid over
    /// the window, fading out. Started here when the page or theme differs from the last frame.
    fn transitions(&mut self, window: &mut Window) -> (f32, Option<Hsla>) {
        let now = Instant::now();
        if self.page != self.shown.0 {
            self.page_since = Some(now);
        }
        if self.dark != self.shown.1 {
            self.theme_fade = Some((Palette::get(self.shown.1).gray_bg, now));
        }
        self.shown = (self.page, self.dark);
        let ease = |since: Instant, length: Duration| {
            let t = (now.duration_since(since).as_secs_f32() / length.as_secs_f32()).min(1.);
            1. - (1. - t).powi(3)
        };
        let page_t = self.page_since.map_or(1., |since| ease(since, PAGE_FADE));
        if page_t >= 1. {
            self.page_since = None;
        }
        let fade = self.theme_fade.and_then(|(color, since)| {
            let t = ease(since, THEME_FADE);
            (t < 1.).then(|| color.opacity(0.85 * (1. - t)))
        });
        if fade.is_none() {
            self.theme_fade = None;
        }
        if self.page_since.is_some() || fade.is_some() {
            window.request_animation_frame();
        }
        (page_t, fade)
    }

    /// GPUI keeps the last pointer position when the pointer leaves the window, so whatever was
    /// under it (often a title bar button the pointer left through quickly) stayed highlighted.
    /// A move far outside the window, once it is left, clears that; a real move redoes it.
    /// Windows also reports a leave when the pointer only moves onto the title bar or its
    /// buttons, which it hit-tests by the last position, so the pointer must really be outside.
    fn clear_hover_on_leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = window.mouse_position();
        let size = window.viewport_size();
        let inside = last.x >= px(0.) && last.y >= px(0.) && last.x < size.width && last.y < size.height;
        if inside && !window.is_window_hovered() {
            cx.defer_in(window, |_, window, cx| {
                if !pointer_outside(window) {
                    return;
                }
                let modifiers = window.modifiers();
                window.dispatch_event(
                    PlatformInput::MouseMove(MouseMoveEvent {
                        position: point(px(-10_000.), px(-10_000.)),
                        pressed_button: None,
                        modifiers,
                    }),
                    cx,
                );
            });
        }
    }
}

#[cfg(windows)]
fn pointer_outside(window: &Window) -> bool {
    use winapi::{shared::windef::RECT, um::winuser::GetWindowRect};
    let (Some(hwnd), Some((x, y))) = (super::native_window(window), crate::platform::windows::get_cursor_pos()) else {
        return true;
    };
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return true;
    }
    x < rect.left || x >= rect.right || y < rect.top || y >= rect.bottom
}

#[cfg(not(windows))]
fn pointer_outside(_window: &Window) -> bool {
    true
}

fn load_background() -> Option<Arc<Image>> {
    let url = crate::personal::background::load();
    let bytes = super::decode_data_url(&url)?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes)))
}
