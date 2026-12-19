use std::time::Duration;

use ui_gpui::gpui_kit::{
    component::{
        h_flex, v_flex,
        button::{Button, ButtonVariants as _},
        input::{Input, InputState},
        menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
        Sizable as _,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{
    format_id, icons, main_window::MainWindow, parse_connect_text, path_icon, translate,
};
use crate::ui_interface::{self as ui, get_option, is_option_fixed, set_option};

impl MainWindow {
    pub(crate) fn render_home(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .size_full()
            .p_4()
            .gap_4()
            .items_start()
            .child(
                v_flex()
                    .w(px(300.))
                    .flex_shrink_0()
                    .gap_4()
                    .child(div().child(self.render_device_card(cx)))
                    .child(div().child(self.render_connect_card(cx))),
            )
            .child(div().flex_1().min_w_0().h_full().child(self.peers.clone()))
    }

    pub(crate) fn card(&self) -> Div {
        let p = self.palette();
        let s = self.surfaces();
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .p_4()
            .rounded(px(10.))
            .bg(s.card)
            .border_1()
            .border_color(s.edge.unwrap_or(p.border))
            .when(s.edge.is_none(), |this| this.shadow_xs())
    }

    fn card_title(&self, text: &str) -> Div {
        div()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.palette().light_text)
            .child(text.to_owned())
    }

    fn render_device_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let st = self.status.clone();
        let id = if st.key_confirmed {
            format_id(&st.id)
        } else {
            translate("Generating ...")
        };
        self.card()
            .child(
                h_flex()
                    .justify_between()
                    .h(px(32.))
                    .child(self.card_title("本机 ID"))
                    .when(st.key_confirmed, |this| {
                        this.child(
                            Button::new("copy-id")
                                .ghost()
                                .icon(path_icon(if self.copied { icons::CHECK } else { icons::COPY }))
                                .label(if self.copied { "已复制" } else { "复制" })
                                .tooltip("复制 ID 和密码")
                                .on_click(cx.listener(|this, _, _, cx| this.copy_id(cx))),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(px(28.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .font_features(super::tabular_nums())
                    .text_color(p.text)
                    .child(id),
            )
            .child(self.render_password(cx))
            .when(!st.system_error.is_empty(), |this| {
                this.child(div().text_color(p.danger).child(st.system_error.clone()))
            })
    }

    fn one_time_hidden(&self) -> bool {
        self.passwords.approve_mode == "click" || self.passwords.method == "use-permanent-password"
    }

    fn copy_id(&mut self, cx: &mut Context<Self>) {
        let mut text = format!("ID: {}", self.status.id);
        if !self.one_time_hidden() && !self.passwords.temporary.is_empty() {
            text += &format!(
                "\n{}: {}",
                translate("One-time Password"),
                self.passwords.temporary
            );
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            this.update(cx, |this, cx| {
                this.copied = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn render_password(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let hidden = self.one_time_hidden();
        let value = if hidden {
            "-".to_owned()
        } else {
            self.passwords.temporary.clone()
        };
        let weak = cx.weak_entity();
        v_flex()
            .gap_1()
            .child(self.card_title(&translate("One-time Password")))
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::MEDIUM)
                            .font_features(super::tabular_nums())
                            .child(value),
                    )
                    .when(!hidden, |this| {
                        this.child(
                            Button::new("refresh-password")
                                .ghost()
                                .icon(path_icon(icons::REFRESH))
                                .tooltip("刷新一次性密码")
                                .on_click(|_, _, _| ui::update_temporary_password()),
                        )
                    })
                    .child(
                        Button::new("edit-password")
                            .ghost()
                            .icon(path_icon(icons::EDIT))
                            .tooltip("密码与验证方式")
                            .dropdown_menu(move |menu, _, _| password_menu(menu, weak.clone())),
                    ),
            )
    }

    fn render_connect_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.palette();
        let s = self.surfaces();
        let show_pw = self.show_pw;
        let field = |input: &Entity<InputState>, suffix: AnyElement| {
            Input::new(input)
                .appearance(true)
                .bg(s.control)
                .suffix(suffix)
        };
        self.card()
            .child(h_flex().h(px(32.)).child(self.card_title("远程 ID 或 IP")))
            .child(field(
                &self.remote_id,
                Button::new("paste")
                    .ghost()
                    .small()
                    .icon(path_icon(icons::PASTE).size(px(16.)))
                    .tooltip("粘贴 ID 和随附的密码")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let text = cx
                            .read_from_clipboard()
                            .and_then(|item| item.text())
                            .unwrap_or_default();
                        let (id, pw) = parse_connect_text(&text);
                        if !id.is_empty() {
                            this.set_remote(&id, &pw, window, cx);
                        } else {
                            super::dialogs::message(window, cx, "粘贴", "剪贴板里没有可用的 ID 或 IP");
                        }
                    }))
                    .into_any_element(),
            ))
            .child(field(
                &self.remote_pw,
                Button::new("toggle-password")
                    .ghost()
                    .small()
                    .icon(path_icon(if show_pw { icons::EYE_OFF } else { icons::EYE }).size(px(16.)))
                    .tooltip("显示/隐藏密码")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_pw = !this.show_pw;
                        let masked = !this.show_pw;
                        this.remote_pw
                            .update(cx, |s, cx| s.set_masked(masked, window, cx));
                        cx.notify();
                    }))
                    .into_any_element(),
            ))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("connect")
                            .primary()
                            .flex_1()
                            .label(translate("Connect"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.connect("connect", window, cx)
                            })),
                    )
                    .child(
                        Button::new("file-transfer")
                            .outline()
                            .flex_1()
                            .label(translate("Transfer file"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.connect("file-transfer", window, cx)
                            })),
                    ),
            )
            .text_color(p.text)
    }
}

/// The menu behind the pencil next to the one-time password (`PasswordArea` in index.tis).
fn password_menu(menu: PopupMenu, main: WeakEntity<MainWindow>) -> PopupMenu {
    let approve = get_option("approve-mode".to_owned());
    let method = get_option("verification-method".to_owned());
    let length = get_option("temporary-password-length".to_owned());
    let approve_fixed = is_option_fixed("approve-mode");
    let method_fixed = is_option_fixed("verification-method");
    let length_fixed = is_option_fixed("temporary-password-length");
    let show_password = approve != "click";
    let has_local = ui::is_local_permanent_password_set();
    let changes_disabled = ui::get_builtin_option("disable-change-permanent-password") == "Y";

    let refresh = {
        let main = main.clone();
        move |cx: &mut App| {
            main.update(cx, |_, cx| cx.notify()).ok();
        }
    };
    let option_item = |label: String, key: &'static str, value: &'static str, checked: bool, fixed: bool| {
        let refresh = refresh.clone();
        PopupMenuItem::new(label)
            .checked(checked)
            .disabled(fixed)
            .on_click(move |_, _, cx| {
                set_option(key.to_owned(), value.to_owned());
                if key == "temporary-password-length" {
                    ui::update_temporary_password();
                }
                refresh(cx);
            })
    };
    let both_methods = method != "use-temporary-password" && method != "use-permanent-password";
    let mut menu = menu
        .item(option_item(translate("Accept sessions via password"), "approve-mode", "password", approve == "password", approve_fixed))
        .item(option_item(translate("Accept sessions via click"), "approve-mode", "click", approve == "click", approve_fixed))
        .item(option_item(translate("Accept sessions via both"), "approve-mode", "", approve != "password" && approve != "click", approve_fixed));
    if show_password {
        menu = menu
            .separator()
            .item(option_item(translate("Use one-time password"), "verification-method", "use-temporary-password", method == "use-temporary-password", method_fixed))
            .item(option_item(translate("Use permanent password"), "verification-method", "use-permanent-password", method == "use-permanent-password", method_fixed))
            .item(option_item(translate("Use both passwords"), "verification-method", "use-both-passwords", both_methods, method_fixed))
            .separator();
        if !changes_disabled {
            let set_main = main.clone();
            let clear = refresh.clone();
            menu = menu
                .item(
                    PopupMenuItem::new(translate("Set permanent password"))
                        .disabled(method == "use-temporary-password")
                        .on_click(move |_, window, cx| {
                            super::dialogs::permanent_password(window, cx, set_main.clone())
                        }),
                )
                .item(
                    PopupMenuItem::new(translate("Clear permanent password"))
                        .disabled(!has_local)
                        .on_click(move |_, window, cx| {
                            if !ui::set_permanent_password_with_result(String::new()) {
                                super::dialogs::message(window, cx, &translate("Clear permanent password"), super::dialogs::PASSWORD_NOT_SAVED);
                            }
                            clear(cx);
                        }),
                );
        }
        let length = if ["6", "8", "10"].contains(&length.as_str()) { length } else { "6".to_owned() };
        menu = menu.label(translate("One-time password length"));
        for value in ["6", "8", "10"] {
            menu = menu.item(option_item(value.to_owned(), "temporary-password-length", value, length == value, length_fixed));
        }
    }
    let tfa_main = main.clone();
    menu.separator().item(
        PopupMenuItem::new(translate("enable-2fa-title"))
            .checked(ui::has_valid_2fa())
            .on_click(move |_, window, cx| {
                if ui::has_valid_2fa() {
                    set_option("2fa".to_owned(), String::new());
                    tfa_main.update(cx, |_, cx| cx.notify()).ok();
                } else {
                    super::dialogs::two_factor(window, cx);
                }
            }),
    )
}
