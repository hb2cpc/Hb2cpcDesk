//! Phase 0 feasibility window: custom title bar, CJK text, IME input, a switch and theme
//! following the system. Run with RUST_LOG=info to see the GPU GPUI picks.
use ui_gpui::gpui_kit::{
    component::{
        button::{Button, ButtonVariants as _},
        input::{Input, InputState},
        switch::Switch,
        theme::{Theme, ThemeMode},
        ActiveTheme as _, TitleBar,
    },
    *,
};

struct Probe {
    input: Entity<InputState>,
    clicks: usize,
    dark: bool,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(TitleBar::new().child(div().child("Hb2cpcDesk · GPUI 测试")))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_6()
                    .child(div().text_xl().child("本机 ID 123 456 789"))
                    .child(Input::new(&self.input))
                    .child(
                        Switch::new("dark")
                            .label("深色")
                            .checked(self.dark)
                            .on_click(cx.listener(|this, checked: &bool, window, cx| {
                                this.dark = *checked;
                                let mode = if this.dark { ThemeMode::Dark } else { ThemeMode::Light };
                                Theme::change(mode, Some(window), cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("count")
                            .primary()
                            .label(format!("点击次数 {}", self.clicks))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.clicks += 1;
                                cx.notify();
                            })),
                    ),
            )
    }
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(762.), px(480.)), cx)),
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
                let dark = cx.theme().mode.is_dark();
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("远程 ID 或 IP（试试中文输入法）"));
                cx.new(|_| Probe { input, clicks: 0, dark })
            })
            .detach_and_log_err(cx);
        });
}
