//! The TCP / RDP tunnel page (`PortForward` in src/ui/port_forward.tis).

use ui_gpui::gpui_kit::{
    component::{
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputState},
        v_flex, ActiveTheme as _, Sizable as _,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{icons, path_icon, session::GpuiSession, translate, Palette};

pub(crate) struct PortForward {
    session: GpuiSession,
    port: Entity<InputState>,
    host: Entity<InputState>,
    remote_port: Entity<InputState>,
}

impl PortForward {
    pub fn new(session: GpuiSession, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            session,
            port: cx.new(|cx| InputState::new(window, cx)),
            host: cx.new(|cx| InputState::new(window, cx).placeholder("localhost")),
            remote_port: cx.new(|cx| InputState::new(window, cx)),
        }
    }

    /// The tunnel given on the command line, if any; such a window cannot add or remove one.
    fn fixed(&self) -> Option<(String, String, String)> {
        if self.session.is_rdp() {
            return Some((String::new(), String::new(), "RDP".to_owned()));
        }
        let args: Vec<&String> = self
            .session
            .args
            .iter()
            .filter(|arg| !arg.starts_with("--"))
            .collect();
        match args.as_slice() {
            [] => None,
            [port, rest @ ..] => Some((
                port.to_string(),
                rest.first().map(|s| s.to_string()).unwrap_or_default(),
                rest.get(1).map(|s| s.to_string()).unwrap_or_default(),
            )),
        }
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let number = |input: &Entity<InputState>, cx: &Context<Self>| {
            input.read(cx).value().trim().parse::<u16>().map_or(0, i32::from)
        };
        let port = number(&self.port, cx);
        let remote_port = number(&self.remote_port, cx);
        if port <= 0 || remote_port <= 0 {
            super::dialogs::message(window, cx, &translate("TCP tunneling"), "本地端口和远程端口都要填写 1 到 65535 之间的数字");
            return;
        }
        let host = self.host.read(cx).value().trim().to_owned();
        self.session.add_port_forward(port, host, remote_port);
        cx.notify();
    }
}

impl Render for PortForward {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::get(cx.theme().mode.is_dark());
        let fixed = self.fixed();
        let rdp = self.session.is_rdp();
        let tunnels: Vec<(String, String, String)> = match &fixed {
            Some(tunnel) => vec![tunnel.clone()],
            None => self
                .session
                .load_config()
                .port_forwards
                .into_iter()
                .map(|(port, host, remote)| (port.to_string(), host, remote.to_string()))
                .collect(),
        };
        let cell = |content: AnyElement| div().flex_1().min_w_0().child(content);
        let arrow = || {
            div()
                .w(px(28.))
                .flex()
                .justify_center()
                .text_color(p.lighter_text)
                .child("→")
        };
        let header = h_flex()
            .px_3()
            .py_2()
            .text_size(px(12.))
            .text_color(p.lighter_text)
            .child(cell(translate("Local Port").into_any_element()))
            .child(arrow().invisible())
            .child(cell(translate("Remote Host").into_any_element()))
            .child(cell(translate("Remote Port").into_any_element()))
            .when(fixed.is_none(), |this| {
                this.child(div().w(px(72.)).child(translate("Action")))
            });
        let mut rows = v_flex();
        if fixed.is_none() {
            rows = rows.child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_1()
                    .border_t_1()
                    .border_color(p.border)
                    .child(cell(Input::new(&self.port).small().into_any_element()))
                    .child(arrow())
                    .child(cell(Input::new(&self.host).small().into_any_element()))
                    .child(cell(Input::new(&self.remote_port).small().into_any_element()))
                    .child(
                        div().w(px(72.)).pl_2().child(
                            Button::new("add-tunnel")
                                .primary()
                                .small()
                                .label(translate("Add"))
                                .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                        ),
                    ),
            );
        }
        for (i, (port, host, remote)) in tunnels.iter().enumerate() {
            let removable = port.parse::<i32>().ok().filter(|_| fixed.is_none());
            let local = if rdp {
                let local = Button::new("new-rdp")
                    .primary()
                    .small()
                    .label("New RDP")
                    .on_click(cx.listener(|this, _, _, _| this.session.new_rdp()));
                h_flex().child(local).into_any_element()
            } else {
                port.clone().into_any_element()
            };
            rows = rows.child(
                h_flex()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(p.border)
                    .child(cell(local))
                    .child(arrow())
                    .child(cell(
                        if host.is_empty() { "localhost".to_owned() } else { host.clone() }
                            .into_any_element(),
                    ))
                    .child(cell(remote.clone().into_any_element()))
                    .when_some(removable, |this, port| {
                        this.child(
                            div().w(px(72.)).child(
                                Button::new(("remove-tunnel", i))
                                    .ghost()
                                    .small()
                                    .icon(path_icon(icons::CLOSE))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.session.remove_port_forward(port);
                                        cx.notify();
                                    })),
                            ),
                        )
                    }),
            );
        }
        v_flex()
            .size_full()
            .p_4()
            .gap_3()
            .when(!tunnels.is_empty(), |this| {
                this.child(
                    v_flex()
                        .items_center()
                        .gap_1()
                        .p_3()
                        .rounded(px(10.))
                        .bg(p.positive)
                        .text_color(white())
                        .child(div().text_size(px(16.)).child(translate("Listening ...")))
                        .child(
                            div()
                                .text_size(px(13.))
                                .opacity(0.85)
                                .child(translate("not_close_tcp_tip")),
                        ),
                )
            })
            .child(
                v_flex()
                    .rounded(px(10.))
                    .bg(p.bg)
                    .border_1()
                    .border_color(p.border)
                    .child(header)
                    .child(rows),
            )
    }
}
