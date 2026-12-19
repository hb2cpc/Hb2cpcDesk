//! Dialogs of the main window: the msgbox ones in src/ui/index.tis and src/ui/ab.tis.

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc, time::Duration};

use ::base::config::keys;
use ui_gpui::gpui_kit::{
    component::{
        h_flex, v_flex,
        button::{Button, ButtonVariants as _},
        input::{Input, InputState},
        scroll::ScrollableElement as _,
        ActiveTheme as _, WindowExt as _,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{icons, main_window::MainWindow, path_icon, smooth_scroll::SmoothScroll, translate};
use crate::ui_interface as ui;

pub(crate) const PASSWORD_NOT_SAVED: &str = "没有保存成功：后台服务没有响应。请稍后重试。";

type OnOk = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

fn footer(ok_label: &str, cancel: bool, on_ok: OnOk) -> impl IntoElement {
    h_flex()
        .w_full()
        .justify_end()
        .gap_2()
        .when(cancel, |this| {
            this.child(
                Button::new("dialog-cancel")
                    .outline()
                    .label(translate("Cancel"))
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
        })
        .child(
            Button::new("dialog-ok")
                .primary()
                .label(ok_label.to_owned())
                .on_click(move |_, window, cx| {
                    if on_ok(window, cx) {
                        window.close_dialog(cx);
                    }
                }),
        )
}

fn error_line(error: &Rc<RefCell<String>>, cx: &App) -> impl IntoElement {
    let text = error.borrow().clone();
    div()
        .min_h(px(18.))
        .text_size(px(13.))
        .text_color(cx.theme().danger)
        .child(text)
}

fn field(label: &str, input: &Entity<InputState>) -> impl IntoElement {
    h_flex()
        .gap_3()
        .child(div().w(px(32.)).flex_shrink_0().child(label.to_owned()))
        .child(div().flex_1().child(Input::new(input)))
}

pub(crate) fn message(window: &mut Window, cx: &mut App, title: &str, text: &str) {
    let (title, text) = (title.to_owned(), text.to_owned());
    window.open_dialog(cx, move |dialog, _, _| {
        let dialog = dialog.text_size(px(14.));
        dialog
            .title(title.clone())
            .w(px(420.))
            .child(div().py_2().child(text.clone()))
            .footer(footer(&translate("OK"), false, Rc::new(|_, _| true)))
    });
}

/// Asks before downloading and installing the version `release` describes.
pub(crate) fn update_available(window: &mut Window, cx: &mut App, release: &serde_json::Value) {
    let version = release["version"].as_str().unwrap_or_default().to_owned();
    let notes = release["notes"].as_str().unwrap_or_default().to_owned();
    let size = release["size"].as_f64().unwrap_or_default() / 1_048_576.;
    // The main window's next poll shows the progress.
    let on_ok: OnOk = Rc::new(|_, _| {
        crate::personal::update::handle("install");
        true
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let dialog = dialog.text_size(px(14.));
        dialog
            .title(format!("发现新版本 {version}"))
            .w(px(440.))
            .child(
                v_flex()
                    .gap_3()
                    .py_2()
                    .child(notes.clone())
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(cx.theme().muted_foreground)
                            .child(format!(
                                "将下载 {size:.1} MB 并自动安装，完成后重新打开程序。安装时会断开正在进行的远程连接。"
                            )),
                    ),
            )
            .footer(footer("立即更新", true, on_ok.clone()))
    });
}

/// "更新日志" of the About group. The text uses only `## `, `### `, `- ` and plain lines.
pub(crate) fn changelog(window: &mut Window, cx: &mut App) {
    let body = cx.new(|_| Changelog::default());
    window.open_dialog(cx, move |dialog, _, _| {
        let dialog = dialog.text_size(px(14.));
        dialog
            .title("更新日志")
            .w(px(420.))
            .child(body.clone())
            .footer(footer(&translate("OK"), false, Rc::new(|_, _| true)))
    });
}

/// The dialog's own scroll area jumps a whole wheel step and keeps its handle to itself, so the
/// text scrolls in one that fits inside it.
#[derive(Default)]
struct Changelog {
    scroll: ScrollHandle,
    smooth: SmoothScroll,
}

impl Render for Changelog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.smooth.step(&self.scroll) {
            window.request_animation_frame();
        }
        // Dialog margins, title and footer take about 145px.
        let height = (window.viewport_size().height - px(160.)).max(px(120.)).min(px(520.));
        let muted = cx.theme().muted_foreground;
        let lines = include_str!("../../res/personal/changelog.md")
            .lines()
            .filter(|line| !line.trim().is_empty())
            .enumerate()
            .map(|(i, line)| {
                if let Some(version) = line.strip_prefix("## ") {
                    div()
                        .when(i > 0, |this| this.pt_6())
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(version)
                        .into_any_element()
                } else if let Some(section) = line.strip_prefix("### ") {
                    div().pt_3().font_weight(FontWeight::SEMIBOLD).child(section).into_any_element()
                } else if let Some(item) = line.strip_prefix("- ") {
                    h_flex()
                        .items_start()
                        .gap_2()
                        .child(div().flex_shrink_0().text_color(muted).child("•"))
                        .child(div().flex_1().min_w_0().child(item))
                        .into_any_element()
                } else {
                    div().text_color(muted).child(line).into_any_element()
                }
            });
        // Reaches over the dialog's 16px padding, so the scrollbar sits at its edge.
        div()
            .relative()
            .mr(px(-16.))
            .child(
                div()
                    .id("changelog-scroll")
                    .max_h(height)
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(v_flex().gap_1p5().py_2().pr_4().children(lines)),
            )
            .vertical_scrollbar(&self.smooth.bar(&self.scroll))
    }
}

/// "服务器连通性测试", opened from the status pill in the title bar.
pub(crate) fn server_test(window: &mut Window, cx: &mut App) {
    let result: Rc<RefCell<Option<serde_json::Value>>> = Default::default();
    let first = crate::personal::connectivity::test_servers(true);
    if !first.is_empty() {
        *result.borrow_mut() = serde_json::from_str(&first).ok();
    }
    let shown = result.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let dialog = dialog.text_size(px(14.));
        let theme = cx.theme();
        let body = match &*shown.borrow() {
            None => div().py_2().child("正在测试已保存的 ID 和中继服务器…").into_any_element(),
            Some(r) if r["error"].is_string() => {
                div().py_2().child(r["error"].as_str().unwrap_or_default().to_owned()).into_any_element()
            }
            Some(r) => {
                let row = |label: &str, v: &serde_json::Value| {
                    let ok = v["ok"].as_bool().unwrap_or_default();
                    let host = v["host"].as_str().unwrap_or_default();
                    let address = v["address"].as_str().unwrap_or_default();
                    h_flex()
                        .gap_3()
                        .py_2()
                        .border_b_1()
                        .border_color(theme.border)
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(label.to_owned()))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(theme.muted_foreground)
                                        .child(if address.is_empty() {
                                            host.to_owned()
                                        } else {
                                            format!("{host}  ·  {address}")
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_right()
                                .text_color(if ok { theme.success } else { theme.danger })
                                .child(v["detail"].as_str().unwrap_or_default().to_owned()),
                        )
                };
                v_flex()
                    .child(row("ID 服务器", &r["id"]))
                    .child(row("中继服务器", &r["relay"]))
                    .child(
                        div()
                            .pt_2()
                            .text_size(px(13.))
                            .text_color(theme.muted_foreground)
                            .child("中继仅检查 TCP 端口。代理可能返回虚拟 IP，多个域名也可能指向同一台服务器。"),
                    )
                    .into_any_element()
            }
        };
        dialog
            .title("服务器连通性测试")
            .w(px(520.))
            .child(body)
            .footer(footer(&translate("OK"), false, Rc::new(|_, _| true)))
    });
    if result.borrow().is_some() {
        return;
    }
    window
        .spawn(cx, async move |cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                let report = crate::personal::connectivity::test_servers(false);
                if report.is_empty() {
                    continue;
                }
                *result.borrow_mut() = Some(serde_json::from_str(&report).unwrap_or_default());
                cx.update(|window, _| window.refresh()).ok();
                break;
            }
        })
        .detach();
}

/// `open_custom_server_dialog` in src/ui/index.tis, with the official client's copy / paste-import.
pub(crate) fn server_config(window: &mut Window, cx: &mut App, main: WeakEntity<MainWindow>) {
    let old_id = ui::get_option(keys::OPTION_CUSTOM_RENDEZVOUS_SERVER);
    let old_key = ui::get_option(keys::OPTION_KEY);
    let input = |value: &str, placeholder: &'static str, window: &mut Window, cx: &mut App| {
        let value = value.to_owned();
        cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).default_value(value))
    };
    let id = input(&old_id, "域名或 IP，例如 example.com", window, cx);
    let key = input(&old_key, "服务器公钥", window, cx);
    let error: Rc<RefCell<String>> = Default::default();
    let status: Rc<RefCell<String>> = Default::default();

    let read = {
        let (id, key) = (id.clone(), key.clone());
        move |cx: &App| {
            (
                id.read(cx).value().trim().to_owned(),
                key.read(cx).value().trim().to_owned(),
            )
        }
    };
    let on_ok: OnOk = {
        let (read, error) = (read.clone(), error.clone());
        Rc::new(move |window, cx| {
            let (id, key) = read(cx);
            let id_changed = id != old_id;
            if !id_changed && key == old_key {
                return true;
            }
            let fail = |text: String, window: &mut Window| {
                *error.borrow_mut() = text;
                window.refresh();
                false
            };
            if !id.is_empty() {
                let err = ui::test_if_valid_server(id.clone(), true);
                if !err.is_empty() {
                    return fail(format!("{}: {err}", translate("ID Server")), window);
                }
            }
            let mut options: HashMap<String, String> = serde_json::from_str(&ui::get_options()).unwrap_or_default();
            let relay = crate::personal::connectivity::relay_for_id(&id);
            for (name, value) in [
                (keys::OPTION_CUSTOM_RENDEZVOUS_SERVER, id),
                (keys::OPTION_RELAY_SERVER, relay),
                (keys::OPTION_KEY, key),
            ] {
                if value.is_empty() {
                    options.remove(name);
                } else {
                    options.insert(name.to_owned(), value);
                }
            }
            if let Err(err) = ui::set_options(options) {
                return fail(format!("{}: {err}", translate("Failed")), window);
            }
            if id_changed {
                ui::request_connect_status();
                main.update(cx, |main, cx| {
                    main.status.num = 0;
                    cx.notify();
                }).ok();
            }
            true
        })
    };
    let flash = {
        let status = status.clone();
        move |text: &str, window: &mut Window, cx: &mut App| {
            *status.borrow_mut() = text.to_owned();
            window.refresh();
            let status = status.clone();
            window
                .spawn(cx, async move |cx| {
                    cx.background_executor().timer(Duration::from_millis(1800)).await;
                    status.borrow_mut().clear();
                    cx.update(|window, _| window.refresh()).ok();
                })
                .detach();
        }
    };
    window.open_dialog(cx, move |dialog, _, cx| {
        let dialog = dialog.text_size(px(14.));
        let copy = {
            let (read, flash) = (read.clone(), flash.clone());
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let (id, key) = read(cx);
                let relay = crate::personal::connectivity::relay_for_id(&id);
                let text = crate::ui::encode_server_config(&id, &relay, "", &key);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                flash("已复制", window, cx);
            }
        };
        let paste = {
            let (id, key, flash) = (id.clone(), key.clone(), flash.clone());
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let text = cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default();
                let Some([host, _, _, k]) = crate::ui::decode_server_config(&text) else {
                    flash("剪贴板无有效配置", window, cx);
                    return;
                };
                for (input, value) in [(&id, host), (&key, k)] {
                    input.update(cx, |s, cx| s.set_value(value, window, cx));
                }
                flash("已导入，点确认保存", window, cx);
            }
        };
        let muted = cx.theme().muted_foreground;
        let stacked = |label: String, input: &Entity<InputState>| {
            v_flex()
                .gap_1p5()
                .child(div().text_size(px(13.)).text_color(muted).child(label))
                .child(Input::new(input))
        };
        let on_ok = on_ok.clone();
        dialog
            .title(translate("ID Server"))
            .w(px(540.))
            .child(
                v_flex()
                    .gap_4()
                    .pt_1()
                    .pb_2()
                    .child(stacked(translate("ID Server"), &id))
                    .child(stacked(translate("Key"), &key))
                    .when(!error.borrow().is_empty(), |this| this.child(error_line(&error, cx))),
            )
            .footer(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("server-copy")
                            .ghost()
                            .icon(path_icon(icons::COPY))
                            .label("复制配置")
                            .on_click(copy),
                    )
                    .child(
                        Button::new("server-paste")
                            .ghost()
                            .icon(path_icon(icons::PASTE))
                            .label("粘贴导入")
                            .on_click(paste),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(muted)
                            .child(status.borrow().clone()),
                    )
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
                                if on_ok(window, cx) {
                                    window.close_dialog(cx);
                                }
                            }),
                    ),
            )
    });
}

/// "设置固定密码" (`showPermanentPassword` in src/ui/index.tis).
pub(crate) fn permanent_password(window: &mut Window, cx: &mut App, main: WeakEntity<MainWindow>) {
    let password = cx.new(|cx| InputState::new(window, cx).masked(true));
    let confirmation = cx.new(|cx| InputState::new(window, cx).masked(true));
    let error: Rc<RefCell<String>> = Default::default();
    let tip = if ui::is_local_permanent_password_set() {
        Some(translate("password-hidden-tip"))
    } else if ui::is_permanent_password_set() {
        Some(translate("preset-password-in-use-tip"))
    } else {
        None
    };
    let on_ok: OnOk = {
        let (password, confirmation, error) = (password.clone(), confirmation.clone(), error.clone());
        Rc::new(move |window, cx| {
            let p0 = password.read(cx).value().trim().to_owned();
            let p1 = confirmation.read(cx).value().trim().to_owned();
            let message = if p0.is_empty() && p1.is_empty() {
                return true;
            } else if p0.chars().count() < 6 {
                translate("Too short, at least 6 characters.")
            } else if p0 != p1 {
                translate("The confirmation is not identical.")
            } else if !ui::set_permanent_password_with_result(p0) {
                PASSWORD_NOT_SAVED.to_owned()
            } else {
                main.update(cx, |_, cx| cx.notify()).ok();
                return true;
            };
            *error.borrow_mut() = message;
            window.refresh();
            false
        })
    };
    window.open_dialog(cx, move |dialog, _, cx| {
        let dialog = dialog.text_size(px(14.));
        dialog
            .title(translate("Set permanent password"))
            .w(px(320.))
            .child(
                v_flex()
                    .gap_3()
                    .pt_2()
                    .child(field(&translate("Password"), &password))
                    .child(field(&translate("Confirmation"), &confirmation))
                    .when_some(tip.clone(), |this, tip| {
                        this.child(div().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(tip))
                    })
                    .when(!error.borrow().is_empty(), |this| this.child(error_line(&error, cx))),
            )
            .footer(footer(&translate("OK"), true, on_ok.clone()))
    });
}

pub(crate) fn two_factor(window: &mut Window, cx: &mut App) {
    let secret = ui::generate2fa();
    let qr = qrcode_generator::to_png_to_vec(secret, qrcode_generator::QrCodeEcc::Low, 128).unwrap_or_default();
    let image = Arc::new(Image::from_bytes(ImageFormat::Png, qr));
    let code = cx.new(|cx| InputState::new(window, cx));
    let error: Rc<RefCell<String>> = Default::default();
    let on_ok: OnOk = {
        let (code, error) = (code.clone(), error.clone());
        Rc::new(move |window, cx| {
            let value = code.read(cx).value().trim().to_owned();
            if value.is_empty() {
                return false;
            }
            if ui::verify2fa(value) {
                return true;
            }
            *error.borrow_mut() = translate("wrong-2fa-code");
            window.refresh();
            false
        })
    };
    window.open_dialog(cx, move |dialog, _, cx| {
        let dialog = dialog.text_size(px(14.));
        dialog
            .title(translate("enable-2fa-title"))
            .w(px(440.))
            .child(
                v_flex()
                    .gap_3()
                    .py_2()
                    .items_center()
                    .child(div().child(translate("enable-2fa-desc")))
                    .child(img(ImageSource::Image(image.clone())).size(px(160.)))
                    .child(div().w(px(200.)).child(Input::new(&code)))
                    .child(error_line(&error, cx)),
            )
            .footer(footer(&translate("OK"), true, on_ok.clone()))
    });
}

pub(crate) fn uninstall_service(window: &mut Window, cx: &mut App) {
    let error: Rc<RefCell<String>> = Default::default();
    let on_ok: OnOk = {
        let error = error.clone();
        Rc::new(move |window, _| {
            #[cfg(windows)]
            if crate::platform::windows::uninstall_personal_service() {
                crate::platform::windows::quit_personal_portable();
            }
            *error.borrow_mut() = "未能卸载：需要在弹出的管理员授权（UAC）中点“是”".to_owned();
            window.refresh();
            false
        })
    };
    window.open_dialog(cx, move |dialog, _, cx| {
        let dialog = dialog.text_size(px(14.));
        dialog
            .title("卸载服务")
            .w(px(500.))
            .child(
                v_flex()
                    .gap_2()
                    .py_2()
                    .child("将删除这台电脑上的远程控制后台服务和开机自启，然后退出程序。")
                    .child("之后这台电脑无法再被远程控制；以后再次打开本程序会重新安装服务（需要再点一次管理员授权）。")
                    .child(error_line(&error, cx)),
            )
            .footer(footer("卸载", true, on_ok.clone()))
    });
}

pub(crate) fn rename_peer(
    window: &mut Window,
    cx: &mut App,
    id: String,
    alias: String,
    reload: impl Fn(&mut App) + 'static,
) {
    let input = cx.new(|cx| InputState::new(window, cx).default_value(alias.clone()));
    let on_ok: OnOk = {
        let input = input.clone();
        Rc::new(move |_, cx| {
            let name = input.read(cx).value().trim().to_owned();
            if name != alias {
                ui::set_peer_option(id.clone(), "alias".to_owned(), name);
            }
            reload(cx);
            true
        })
    };
    window.open_dialog(cx, move |dialog, _, _| {
        let dialog = dialog.text_size(px(14.));
        dialog
            .title(translate("Rename"))
            .w(px(400.))
            .child(div().py_2().child(Input::new(&input)))
            .footer(footer(&translate("OK"), true, on_ok.clone()))
    });
}
