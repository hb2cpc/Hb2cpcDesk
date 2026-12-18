//! The settings page (`renderSettings` in src/ui/index.tis).

use ::base::config::keys;
use hbb_common::config::{is_disable_settings, is_outgoing_only};
use ui_gpui::gpui_kit::{
    component::{
        h_flex, v_flex,
        button::{Button, ButtonVariants as _},
        menu::{DropdownMenu as _, PopupMenuItem},
        scroll::ScrollableElement as _,
        switch::Switch,
        Disableable as _,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{main_window::MainWindow, path_icon, translate, APP_NAME};
use crate::ui_interface::{self as ui, get_local_option, get_option, is_option_fixed, set_local_option, set_option};

const CODECS: [(&str, &str); 6] = [
    ("auto", "自动"),
    ("vp8", "VP8"),
    ("vp9", "VP9"),
    ("av1", "AV1"),
    ("h264", "H.264"),
    ("h265", "H.265"),
];
const SYSTEM_SOUND: &str = "System Sound";
const CHEVRON_DOWN: &str = "M6 9l6 6 6-6";
const CHEVRON_RIGHT: &str = "M9 6l6 6-6 6";

/// Settings read when the page opens and after each change, so a frame never touches config.
#[derive(Default)]
pub(crate) struct SettingsState {
    theme: String,
    values: std::collections::HashMap<&'static str, bool>,
    fixed: std::collections::HashMap<&'static str, bool>,
    codec: String,
    audio: String,
    devices: Vec<String>,
    service_installed: bool,
    has_hwcodec: bool,
    has_privacy_screen: bool,
    record_dirs: Vec<(&'static str, String, String)>,
}

/// (option, stored locally, true only when the stored value is "Y").
const TOGGLES: [(&str, bool, bool); 10] = [
    ("enable-udp-punch", true, false),
    (keys::OPTION_ENABLE_PRIVACY_MODE, false, true),
    ("enable-hwcodec", false, false),
    ("enable-abr", false, false),
    ("enable-directx-capture", false, false),
    ("enable-audio", false, false),
    ("allow-auto-record-incoming", false, true),
    ("allow-auto-record-outgoing", true, true),
    ("enable-record-session", false, true),
    ("personal-check-update", true, false),
];

impl SettingsState {
    pub fn load() -> Self {
        let disabled = is_disable_settings();
        let mut values = std::collections::HashMap::new();
        let mut fixed = std::collections::HashMap::new();
        for (name, local, only_yes) in TOGGLES {
            let value = if local { get_local_option(name.to_owned()) } else { get_option(name) };
            values.insert(name, if only_yes { value == "Y" } else { value != "N" });
            fixed.insert(name, disabled || is_option_fixed(name));
        }
        values.insert("personal-autostart", get_local_option("personal-autostart".to_owned()) != "N");
        for name in ["codec-preference", "audio-input", "video-save-directory", "windows-service-video-save-directory"] {
            fixed.insert(name, disabled || is_option_fixed(name));
        }
        #[cfg(windows)]
        let service_installed = crate::platform::windows::personal_service_installed();
        #[cfg(not(windows))]
        let service_installed = false;
        let service_recording = cfg!(windows) && !is_outgoing_only() && service_installed;
        let mut record_dirs = vec![(
            "video-save-directory",
            if service_recording { "当前用户录制目录" } else { "录制目录" }.to_owned(),
            ui::video_save_directory(false),
        )];
        if service_recording {
            record_dirs.push((
                "windows-service-video-save-directory",
                "后台服务录制目录".to_owned(),
                ui::video_save_directory(true),
            ));
        }
        let theme = get_local_option("theme".to_owned());
        Self {
            theme: if theme == "light" || theme == "dark" { theme } else { "system".to_owned() },
            values,
            fixed,
            codec: hbb_common::config::UserDefaultConfig::load()
                .get(keys::OPTION_CODEC_PREFERENCE),
            audio: {
                let audio = get_option("audio-input");
                if audio.is_empty() { SYSTEM_SOUND.to_owned() } else { audio }
            },
            devices: std::iter::once(SYSTEM_SOUND.to_owned())
                .chain(crate::ui::get_sound_inputs())
                .collect(),
            service_installed,
            has_hwcodec: ui::has_hwcodec() || ui::has_vram(),
            has_privacy_screen: crate::privacy_mode::is_privacy_mode_supported(),
            record_dirs,
        }
    }
}

fn apply_toggle(name: &str, on: bool) {
    match name {
        "personal-check-update" => set_local_option(name.to_owned(), if on { "" } else { "N" }.to_owned()),
        "personal-autostart" => {
            #[cfg(windows)]
            crate::platform::windows::set_personal_autostart(on);
        }
        "enable-udp-punch" | "allow-auto-record-outgoing" => {
            set_local_option(name.to_owned(), if on { "Y" } else { "N" }.to_owned())
        }
        _ => {
            let enabled = if name == "enable-audio" { !on } else { on };
            set_option(name.to_owned(), if enabled { "Y" } else { "N" }.to_owned());
            if name == "enable-hwcodec" && enabled {
                ui::check_hwcodec();
            }
        }
    }
}

impl MainWindow {
    fn setting_row(&self, title: impl IntoElement, tip: Option<String>, control: impl IntoElement) -> Div {
        let p = self.palette();
        h_flex()
            .min_h(px(56.))
            .px_4()
            .py_2()
            .gap_4()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().child(title))
                    .when_some(tip, |this, tip| {
                        this.child(div().text_size(px(13.)).text_color(p.lighter_text).child(tip))
                    }),
            )
            .child(control)
    }

    fn toggle(&self, name: &'static str, label: &str, cx: &mut Context<Self>) -> Div {
        let st = &self.settings;
        // "enable-audio" is shown as "Mute", the inverse of the stored option.
        let mut checked = st.values.get(name).copied().unwrap_or_default();
        if name == "enable-audio" {
            checked = !checked;
        }
        let disabled = st.fixed.get(name).copied().unwrap_or_default();
        self.setting_row(
            label.to_owned(),
            None,
            Switch::new(name)
                .checked(checked)
                .disabled(disabled)
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    apply_toggle(name, *on);
                    this.settings = SettingsState::load();
                    cx.notify();
                })),
        )
    }

    fn group(&self, title: &str, rows: Vec<AnyElement>) -> impl IntoElement {
        let p = self.palette();
        let s = self.surfaces();
        v_flex()
            .gap_2()
            .child(
                div()
                    .pl_1()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.light_text)
                    .child(title.to_owned()),
            )
            .child(
                v_flex()
                    .rounded(px(10.))
                    .overflow_hidden()
                    .bg(s.card)
                    .border_1()
                    .border_color(s.edge.unwrap_or(p.border))
                    .when(s.edge.is_none(), |this| this.shadow_xs())
                    .children(rows.into_iter().enumerate().map(|(i, row)| {
                        div().when(i > 0, |this| this.border_t_1().border_color(p.border)).child(row)
                    })),
            )
    }

    pub(crate) fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.settings_smooth.step(&self.settings_scroll) {
            window.request_animation_frame();
        }
        let outgoing_only = is_outgoing_only();
        let incoming_only = hbb_common::config::is_incoming_only();
        let disabled = is_disable_settings();
        let show_password = !outgoing_only
            && !disabled
            && ui::get_builtin_option("disable-change-permanent-password") != "Y";
        let show_server = !disabled && ui::get_builtin_option("hide-server-settings") != "Y";

        let mut general = vec![
            self.setting_row("主题", None, self.theme_segment(cx)).into_any_element(),
            self.setting_row(
                "背景图片",
                None,
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("background-choose")
                            .outline()
                            .label("选择图片")
                            .on_click(cx.listener(|_, _, window, cx| choose_background(window, cx))),
                    )
                    .when(self.background.is_some(), |this| {
                        this.child(
                            Button::new("background-reset")
                                .outline()
                                .label("恢复默认")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.change_background("", window, cx)
                                })),
                        )
                    }),
            )
            .into_any_element(),
        ];
        if cfg!(windows) {
            general.push(self.toggle("personal-autostart", "开机自动启动", cx).into_any_element());
        }
        if self.settings.service_installed {
            let p = self.palette();
            general.push(
                self.setting_row(
                    div().text_color(p.danger).child("卸载服务"),
                    Some("移除后台服务和开机启动项，然后退出程序".to_owned()),
                    Button::new("uninstall")
                        .danger()
                        .outline()
                        .label("卸载")
                        .on_click(cx.listener(|_, _, window, cx| super::dialogs::uninstall_service(window, cx))),
                )
                .into_any_element(),
            );
        }

        let mut network = vec![];
        if show_server {
            network.push(
                self.setting_row(
                    translate("ID Server"),
                    None,
                    Button::new("server")
                        .outline()
                        .label("修改")
                        .on_click(cx.listener(|_, _, window, cx| {
                            let main = cx.weak_entity();
                            super::dialogs::server_config(window, cx, main);
                        })),
                )
                .into_any_element(),
            );
        }
        let mut connection = vec![self.toggle("enable-udp-punch", "启用 UDP 打洞", cx).into_any_element()];
        if !outgoing_only && self.settings.has_privacy_screen {
            connection.push(self.toggle(keys::OPTION_ENABLE_PRIVACY_MODE, "允许远控开启隐私屏", cx).into_any_element());
        }

        let mut video = vec![];
        if !incoming_only {
            video.push(self.setting_row("默认编解码", None, self.codec_menu(cx)).into_any_element());
        }
        if self.settings.has_hwcodec {
            video.push(self.toggle("enable-hwcodec", "启用硬件编解码", cx).into_any_element());
        }
        if !outgoing_only {
            video.push(self.toggle("enable-abr", "自适应码率", cx).into_any_element());
        }
        if cfg!(windows) && !outgoing_only {
            video.push(self.toggle("enable-directx-capture", "使用 DirectX 捕获屏幕", cx).into_any_element());
        }

        let audio = vec![
            self.setting_row("输入设备", None, self.audio_menu(cx)).into_any_element(),
            self.toggle("enable-audio", &translate("Mute"), cx).into_any_element(),
        ];

        let mut recording = vec![];
        if !outgoing_only {
            recording.push(self.toggle("allow-auto-record-incoming", "自动录制传入会话", cx).into_any_element());
        }
        if !incoming_only {
            recording.push(self.toggle("allow-auto-record-outgoing", "自动录制传出会话", cx).into_any_element());
        }
        if !outgoing_only {
            recording.push(self.toggle("enable-record-session", "允许控制端录制", cx).into_any_element());
        }
        for (key, label, dir) in self.settings.record_dirs.clone() {
            let fixed = self.settings.fixed.get(key).copied().unwrap_or_default();
            recording.push(
                self.setting_row(
                    label,
                    Some(dir.clone()),
                    Button::new(key)
                        .outline()
                        .label("更改")
                        .disabled(fixed)
                        .on_click(cx.listener(move |_, _, window, cx| choose_record_dir(key, window, cx))),
                )
                .into_any_element(),
            );
        }

        let mut groups = vec![self.group(&translate("General"), general).into_any_element()];
        if show_password {
            groups.push(
                self.group(
                    "安全",
                    vec![self
                        .setting_row(
                            "固定密码",
                            None,
                            Button::new("permanent-password")
                                .outline()
                                .label("设置")
                                .on_click(cx.listener(|_, _, window, cx| {
                                    let main = cx.weak_entity();
                                    super::dialogs::permanent_password(window, cx, main)
                                })),
                        )
                        .into_any_element()],
                )
                .into_any_element(),
            );
        }
        if !network.is_empty() {
            groups.push(self.group("网络", network).into_any_element());
        }
        groups.push(self.advanced_header(cx).into_any_element());
        if self.settings_advanced {
            groups.push(
                v_flex()
                    .relative()
                    .gap_5()
                    .child(self.group("连接", connection))
                    .child(self.group("画面与性能", video))
                    .child(self.group("音频", audio))
                    .child(self.group("录屏", recording))
                    .with_animation(
                        "settings-advanced",
                        Animation::new(std::time::Duration::from_millis(220)).with_easing(ease_out_quint()),
                        |this, t| this.opacity(t).top(px((1. - t) * -8.)),
                    )
                    .into_any_element(),
            );
        }
        groups.push(self.group(&translate("About"), self.about_rows(cx)).into_any_element());

        div()
            .size_full()
            .relative()
            .child(
                div()
                    .id("settings-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll)
                    .child(
                        v_flex()
                            .w_full()
                            .p_4()
                            .gap_5()
                            .children(groups),
                    ),
            )
            .vertical_scrollbar(&self.settings_smooth.bar(&self.settings_scroll))
    }

    /// Folds the less used groups; closed each time the app starts.
    fn advanced_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let s = self.surfaces();
        let open = self.settings_advanced;
        h_flex()
            .id("settings-advanced-toggle")
            .min_h(px(56.))
            .px_4()
            .gap_4()
            .rounded(px(10.))
            .bg(s.card)
            .border_1()
            .border_color(s.edge.unwrap_or(p.border))
            .when(s.edge.is_none(), |this| this.shadow_xs())
            .cursor_pointer()
            .hover(|this| this.bg(s.hover))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::MEDIUM).child("高级设置"))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(p.lighter_text)
                            .child("UDP 打洞、编解码、音频与录屏"),
                    ),
            )
            .child(
                path_icon(if open { CHEVRON_DOWN } else { CHEVRON_RIGHT })
                    .size(px(16.))
                    .text_color(p.lighter_text),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings_advanced = !this.settings_advanced;
                cx.notify();
            }))
    }

    fn theme_segment(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let s = self.surfaces();
        let current = self.settings.theme.clone();
        h_flex()
            .p_0p5()
            .gap_0p5()
            .rounded(px(8.))
            .bg(s.control)
            .border_1()
            .border_color(p.border)
            .children([("system", "跟随系统"), ("light", "浅色"), ("dark", "深色")].map(|(value, label)| {
                let selected = current == value;
                div()
                    .id(value)
                    .px_3()
                    .py_1()
                    .rounded(px(6.))
                    .when(selected, |this| this.bg(p.button.opacity(0.14)).text_color(p.accent).font_weight(FontWeight::SEMIBOLD))
                    .when(!selected, |this| this.cursor_pointer().hover(|s| s.bg(p.menu_hover)))
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let stored = if value == "system" { "" } else { value };
                        set_local_option("theme".to_owned(), stored.to_owned());
                        this.settings = SettingsState::load();
                        this.set_dark(super::is_dark(), window, cx);
                    }))
            }))
    }

    fn codec_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let codec = self.settings.codec.clone();
        let label = CODECS
            .iter()
            .find(|(v, _)| *v == codec)
            .map(|(_, l)| *l)
            .unwrap_or("自动");
        let main = cx.weak_entity();
        Button::new("codec")
            .outline()
            .w(px(160.))
            .label(label)
            .dropdown_caret(true)
            .disabled(self.settings.fixed.get("codec-preference").copied().unwrap_or_default())
            .dropdown_menu(move |mut menu, _, _| {
                for (value, label) in CODECS {
                    let main = main.clone();
                    menu = menu.item(PopupMenuItem::new(label).checked(codec == value || (codec.is_empty() && value == "auto")).on_click(
                        move |_, _, cx| {
                            hbb_common::config::UserDefaultConfig::load().set(
                                ::base::config::keys::OPTION_CODEC_PREFERENCE.to_owned(),
                                value.to_owned(),
                            );
                            main.update(cx, |this, cx| {
                                this.settings = SettingsState::load();
                                cx.notify();
                            })
                            .ok();
                        },
                    ));
                }
                menu
            })
    }

    fn audio_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.settings.audio.clone();
        let devices = self.settings.devices.clone();
        let main = cx.weak_entity();
        Button::new("audio-input")
            .outline()
            .w(px(220.))
            .label(translate(&current))
            .dropdown_caret(true)
            .disabled(self.settings.fixed.get("audio-input").copied().unwrap_or_default())
            .dropdown_menu(move |mut menu, _, _| {
                for name in &devices {
                    let (main, name) = (main.clone(), name.clone());
                    menu = menu.item(PopupMenuItem::new(translate(&name)).checked(name == current).on_click(
                        move |_, _, cx| {
                            let value = if name == SYSTEM_SOUND { String::new() } else { name.clone() };
                            set_option("audio-input".to_owned(), value);
                            main.update(cx, |this, cx| {
                                this.settings = SettingsState::load();
                                cx.notify();
                            })
                            .ok();
                        },
                    ));
                }
                menu
            })
    }

    fn about_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.palette();
        let version = self.update["version"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(ui::get_version);
        let mut rows = vec![h_flex()
            .px_4()
            .py_3()
            .gap_3()
            .child(
                img(ImageSource::Image(std::sync::Arc::new(Image::from_bytes(
                    ImageFormat::Png,
                    super::ICON_PNG.to_vec(),
                ))))
                .size(px(48.)),
            )
            .child(
                v_flex()
                    .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(APP_NAME))
                    .child(div().text_size(px(13.)).text_color(p.lighter_text).child(format!("版本 {version}"))),
            )
            .into_any_element()];
        if !self.update.is_null() {
            rows.push(self.update_row(cx).into_any_element());
            rows.push(
                self.setting_row(
                    "启动时检查更新",
                    Some("每 24 小时最多自动检查一次".to_owned()),
                    Switch::new("check-update")
                        .checked(self.settings.values.get("personal-check-update").copied().unwrap_or(true))
                        .on_click(cx.listener(|this, on: &bool, _, cx| {
                            apply_toggle("personal-check-update", *on);
                            this.settings = SettingsState::load();
                            cx.notify();
                        })),
                )
                .into_any_element(),
            );
        }
        rows.push(
            self.setting_row(
                "更新日志",
                Some("各版本的新功能和改进".to_owned()),
                Button::new("changelog")
                    .outline()
                    .label("查看")
                    .on_click(|_, window, cx| super::dialogs::changelog(window, cx)),
            )
            .into_any_element(),
        );
        let link = |id: &'static str, url: &'static str| {
            Button::new(id)
                .outline()
                .label("访问")
                .on_click(move |_, _, cx| cx.open_url(url))
        };
        rows.push(
            self.setting_row(
                "基于 RustDesk 开源项目",
                Some(format!("RustDesk {} · Copyright © 2026 Purslane Tech Pte. Ltd.", ui::get_version())),
                link("rustdesk", "https://rustdesk.com"),
            )
            .into_any_element(),
        );
        rows.push(
            self.setting_row(
                "GPUI",
                Some("界面使用 GPUI 与 GPUI Kit（Apache-2.0）".to_owned()),
                link("gpui", "https://www.gpui.rs/"),
            )
            .into_any_element(),
        );
        let license = ui::get_license();
        rows.push(
            self.setting_row(
                "许可证",
                Some(if license.is_empty() { "AGPL-3.0".to_owned() } else { license }),
                div(),
            )
            .into_any_element(),
        );
        rows
    }

    fn update_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let info = &self.update["update"];
        let state = info["state"].as_str().unwrap_or_default();
        if state == "available" {
            let release = &info["release"];
            let size = release["size"].as_f64().unwrap_or_default() / 1_048_576.;
            return self.setting_row(
                format!("新版本 {} · {size:.1} MB", release["version"].as_str().unwrap_or_default()),
                release["notes"].as_str().map(str::to_owned),
                Button::new("download-update")
                    .primary()
                    .label("下载新版")
                    .on_click(cx.listener(|this, _, _, cx| this.update_action("download", cx))),
            );
        }
        if state == "saved" {
            let hint = if cfg!(windows) { "请从托盘退出后替换原程序" } else { "请使用系统安装器打开 DEB" };
            return self.setting_row(
                "已下载并通过校验",
                info["path"].as_str().map(str::to_owned),
                div().text_size(px(13.)).child(hint),
            );
        }
        let text = match state {
            "checking" => "正在检查更新…".to_owned(),
            "downloading" => "正在下载并校验安装包…".to_owned(),
            "current" => "已是最新版本".to_owned(),
            "error" => info["message"].as_str().unwrap_or_default().to_owned(),
            _ => String::new(),
        };
        self.setting_row(
            "软件更新",
            (!text.is_empty()).then_some(text),
            Button::new("check-update-now")
                .outline()
                .label("检查更新")
                .disabled(self.update_busy())
                .on_click(cx.listener(|this, _, _, cx| this.update_action("check", cx))),
        )
    }

    fn update_action(&mut self, action: &str, cx: &mut Context<Self>) {
        self.update = crate::personal::update::handle(action).parse().unwrap_or_default();
        cx.notify();
    }

    pub(crate) fn change_background(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        match crate::personal::background::change(path) {
            Ok(_) => self.reload_background(cx),
            Err(err) => super::dialogs::message(window, cx, "背景图片", &err.to_string()),
        }
    }
}

fn choose_background(window: &mut Window, cx: &mut Context<MainWindow>) {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("选择背景图片".into()),
    });
    cx.spawn_in(window, async move |this, cx| {
        if let Ok(Ok(Some(paths))) = paths.await {
            if let Some(path) = paths.into_iter().next() {
                this.update_in(cx, |this, window, cx| {
                    this.change_background(&path.to_string_lossy(), window, cx)
                })
                .ok();
            }
        }
    })
    .detach();
}

fn choose_record_dir(key: &'static str, window: &mut Window, cx: &mut Context<MainWindow>) {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("更改录制目录".into()),
    });
    cx.spawn_in(window, async move |this, cx| {
        if let Ok(Ok(Some(paths))) = paths.await {
            if let Some(path) = paths.into_iter().next() {
                let folder = path.to_string_lossy().to_string();
                if key == "video-save-directory" {
                    set_local_option(key.to_owned(), folder);
                } else {
                    set_option(key.to_owned(), folder);
                }
                this.update(cx, |this, cx| {
                    this.settings = SettingsState::load();
                    cx.notify();
                })
                .ok();
            }
        }
    })
    .detach();
}
