//! The setup window: installs, updates or removes the program with one button. The work itself is
//! in src/platform/windows/personal_install.rs.

use std::{sync::Arc, time::Duration};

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

use super::{apply_theme, icons, is_dark, path_icon, Palette, APP_NAME, ICON_PNG};
use crate::{personal::update::VERSION, platform::windows as platform};

const WINDOW_W: f32 = 440.;
const WINDOW_H: f32 = 380.;
const BAR_W: f32 = 220.;

#[derive(Clone, Copy, PartialEq)]
enum Task {
    Install,
    /// Started by the program itself: no click needed, and the program opens again afterwards.
    Update,
    Uninstall,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Ready,
    Working,
    Done,
    Failed(&'static str),
}

pub fn run_installer_window(args: &[String]) {
    let task = if args[0] == "--setup-uninstall" {
        if platform::relocate_personal_uninstaller() {
            return;
        }
        Task::Uninstall
    } else if args.iter().any(|arg| arg == "--update") {
        Task::Update
    } else {
        Task::Install
    };
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let size = size(px(WINDOW_W), px(WINDOW_H));
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size, cx)),
                window_min_size: Some(size),
                is_resizable: false,
                app_id: Some(APP_NAME.to_owned()),
                ..TitleBar::window_options()
            };
            let opening = gpui_kit::open_window(options, cx, move |window, cx| {
                InstallerWindow::new(task, window, cx)
            });
            super::quit_unless_opened(opening, true, cx);
        });
}

struct InstallerWindow {
    task: Task,
    state: State,
    /// An earlier version is installed, so this replaces it.
    replaces: bool,
    location: String,
    icon: Arc<Image>,
    dark: bool,
}

impl InstallerWindow {
    fn new(task: Task, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let dark = is_dark();
        apply_theme(dark, Some(window), cx);
        window.set_window_title(&match task {
            Task::Uninstall => format!("卸载 {APP_NAME}"),
            _ => format!("安装 {APP_NAME}"),
        });
        cx.new(|cx| {
            let this = cx.weak_entity();
            window.on_window_should_close(cx, move |_, cx| {
                this.update(cx, |this: &mut Self, _| this.may_close()).unwrap_or(true)
            });
            let mut this = Self {
                task,
                state: State::Ready,
                replaces: platform::personal_installed_exe().is_some(),
                location: platform::personal_install_dir()
                    .map(|dir| dir.display().to_string())
                    .unwrap_or_default(),
                icon: Arc::new(Image::from_bytes(ImageFormat::Png, ICON_PNG.to_vec())),
                dark,
            };
            if task == Task::Update {
                this.start(window, cx);
            }
            this
        })
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state == State::Working {
            return;
        }
        self.state = State::Working;
        cx.notify();
        let install = self.task != Task::Uninstall;
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { platform::run_personal_setup(install) })
                .await;
            // The window cannot be closed while this runs.
            this.update_in(cx, |this, window, cx| {
                this.state = match result {
                    Ok(()) => State::Done,
                    Err(message) => State::Failed(message),
                };
                if this.state == State::Done && this.task == Task::Update {
                    this.close(window);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// An update opens the program again, also when it was declined or failed.
    fn may_close(&self) -> bool {
        if self.state == State::Working {
            return false;
        }
        if self.task == Task::Update {
            platform::open_installed_personal(&[]);
        }
        true
    }

    fn close(&self, window: &mut Window) {
        if self.may_close() {
            window.remove_window();
        }
    }

    fn render_controls(&self, p: &Palette, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hovered = window.is_window_hovered();
        let control = |id: &'static str, icon: IconName, bg: Hsla, fg: Hsla| {
            div()
                .id(id)
                .occlude()
                .w(px(44.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.lighter_text)
                .when(hovered, |this| this.hover(move |s| s.bg(bg).text_color(fg)))
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(Icon::new(icon).small())
        };
        let theme = cx.theme();
        let (danger, danger_fg) = (theme.danger, theme.danger_foreground);
        h_flex()
            .h(TITLE_BAR_HEIGHT)
            .flex_shrink_0()
            .child(
                control("setup-minimize", IconName::WindowMinimize, p.menu_hover, p.text)
                    .on_click(|_, window, _| window.minimize_window()),
            )
            .when(self.state != State::Working, |this| {
                this.child(
                    control("setup-close", IconName::WindowClose, danger, danger_fg)
                        .rounded_tr(window_corner_radii(window, cx).top_right)
                        .on_click(cx.listener(|this, _, window, _| this.close(window))),
                )
            })
    }

    fn heading(&self) -> (String, String) {
        match (self.task, self.state) {
            (Task::Uninstall, State::Done) => ("已卸载".to_owned(), format!("{APP_NAME} 已从这台电脑移除")),
            (Task::Uninstall, _) => (
                format!("卸载 {APP_NAME}"),
                "将移除程序和后台服务，保留 ID、密码和设置".to_owned(),
            ),
            (_, State::Done) => ("安装完成".to_owned(), "桌面和开始菜单已有快捷方式".to_owned()),
            _ => (APP_NAME.to_owned(), format!("版本 {}", VERSION.trim())),
        }
    }

    fn render_actions(&self, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let uninstall = self.task == Task::Uninstall;
        let main_button = |id: &'static str, label: &'static str| {
            Button::new(id).w(px(BAR_W)).h(px(42.)).rounded(px(10.)).label(label)
        };
        let note = |text: String, color: Hsla| {
            div().text_size(px(12.)).text_color(color).text_center().child(text)
        };
        let body = v_flex().w_full().items_center().gap_3();
        match self.state {
            State::Working => body
                .pt_3()
                .child(progress(p))
                .child(note(
                    match (uninstall, self.replaces) {
                        (true, _) => "正在卸载…",
                        (_, true) => "正在更新…",
                        _ => "正在安装…",
                    }
                    .to_owned(),
                    p.lighter_text,
                ))
                .into_any_element(),
            State::Done if uninstall => body
                .child(
                    main_button("setup-finish", "完成")
                        .primary()
                        .on_click(cx.listener(|this, _, window, _| this.close(window))),
                )
                .into_any_element(),
            State::Done => body
                .child(main_button("setup-open", "立即打开").primary().on_click(cx.listener(
                    |this, _, window, _| {
                        platform::open_installed_personal(&[]);
                        this.close(window);
                    },
                )))
                .into_any_element(),
            State::Ready | State::Failed(_) => {
                let failed = matches!(self.state, State::Failed(_));
                let label = match (failed, uninstall, self.replaces) {
                    (true, ..) => "重试",
                    (_, true, _) => "卸载",
                    (_, _, true) => "更新",
                    _ => "安装",
                };
                let button = main_button("setup-start", label)
                    .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)));
                body.child(if uninstall { button.danger() } else { button.primary() })
                    .child(match self.state {
                        State::Failed(message) => note(message.to_owned(), p.danger),
                        _ if uninstall => note("正在进行的远程连接会断开".to_owned(), p.lighter_text),
                        _ if self.replaces => {
                            note("会关闭正在运行的程序，并断开远程连接".to_owned(), p.lighter_text)
                        }
                        _ => note(format!("安装到 {}", self.location), p.lighter_text),
                    })
                    .into_any_element()
            }
        }
    }
}

/// How long the work takes is unknown, so the bar only shows that it goes on.
fn progress(p: &Palette) -> impl IntoElement {
    const PART: f32 = 72.;
    div()
        .relative()
        .w(px(BAR_W))
        .h(px(4.))
        .rounded_full()
        .overflow_hidden()
        .bg(p.accent.opacity(0.15))
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(px(PART))
                .rounded_full()
                .bg(p.button)
                .with_animation(
                    "setup-progress",
                    Animation::new(Duration::from_millis(1400)).repeat().with_easing(ease_in_out),
                    |this, t| this.left(px(t * (BAR_W + PART) - PART)),
                ),
        )
}

impl Render for InstallerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(self.dark);
        let (title, subtitle) = self.heading();
        let step = match self.state {
            State::Ready | State::Failed(_) => "setup-ready",
            State::Working => "setup-working",
            State::Done => "setup-done",
        };
        let badge = div()
            .absolute()
            .right(px(-8.))
            .bottom(px(-8.))
            .size(px(32.))
            .rounded_full()
            .border_3()
            .border_color(p.bg)
            .bg(rgb(0x24835e))
            .text_color(white())
            .flex()
            .items_center()
            .justify_center()
            .child(path_icon(icons::CHECK).small());
        let content = v_flex()
            .flex_1()
            .items_center()
            .pt_5()
            .child(
                div()
                    .relative()
                    .child(img(ImageSource::Image(self.icon.clone())).size(px(96.)))
                    .when(self.state == State::Done, |this| this.child(badge)),
            )
            .child(
                div()
                    .mt_6()
                    .text_size(px(24.))
                    .line_height(px(32.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .mt_1()
                    .text_size(px(13.))
                    .text_color(p.light_text)
                    .child(subtitle),
            )
            .child(
                div().mt_8().w_full().px_6().child(self.render_actions(&p, cx)).with_animation(
                    step,
                    Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                    |this, t| this.opacity(t),
                ),
            );
        v_flex()
            .size_full()
            .bg(p.bg)
            .text_color(p.text)
            .font_family(cx.theme().font_family.clone())
            .text_size(px(14.))
            .child(
                TitleBar::new()
                    .window_controls(false)
                    .bg(p.bg)
                    .border_color(p.bg)
                    .child(div().flex_1())
                    .child(self.render_controls(&p, window, cx)),
            )
            .child(content)
    }
}
