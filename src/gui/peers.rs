//! The device list under the cards: tabs, search, rows, the per-device menu and drag to
//! reorder (`SessionList` / `MultipleSessions` in src/ui/ab.tis).

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use hbb_common::config::{LocalConfig, PeerConfig};
use ui_gpui::gpui_kit::{
    component::{
        h_flex, v_flex,
        button::{Button, ButtonVariants as _},
        input::{Input, InputEvent, InputState},
        menu::{PopupMenu, PopupMenuItem},
        scroll::ScrollableElement as _,
        Icon,
    },
    prelude::FluentBuilder as _,
    *,
};

use super::{badge_color, format_id, icons, main_window::MainWindow, path_icon, translate, Palette};
use crate::ui_interface as ui;

const ROW_H: f32 = 56.;
const WINDOWS_LOGO: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><path d='M3 5.1l7.4-1V11.4H3zM11.6 3.9L21 2.6v8.8h-9.4zM3 12.6h7.4v7.3L3 18.9zM11.6 12.6H21v8.8l-9.4-1.3z'/></svg>";
const LINUX_LOGO: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><path fill-rule='evenodd' d='M12 2C15 2 16.6 4.6 16.6 7.6C16.6 9.2 17.2 10.4 18 11.6C19.4 13.6 20.2 15.8 20 17.8C19.8 20.2 16.6 21.6 12 21.6C7.4 21.6 4.2 20.2 4 17.8C3.8 15.8 4.6 13.6 6 11.6C6.8 10.4 7.4 9.2 7.4 7.6C7.4 4.6 9 2 12 2zM12 10.6C14.6 10.6 16.2 13.6 16.2 16.4C16.2 18.8 14.4 20 12 20C9.6 20 7.8 18.8 7.8 16.4C7.8 13.6 9.4 10.6 12 10.6zM9.5 6.4a1.1 1.5 0 1 0 2.2 0a1.1 1.5 0 1 0-2.2 0zM12.3 6.4a1.1 1.5 0 1 0 2.2 0a1.1 1.5 0 1 0-2.2 0zM10.2 8.9C11.2 8.3 12.8 8.3 13.8 8.9C13.1 9.9 10.9 9.9 10.2 8.9z'/><path d='M10.35 6.7a.55 .6 0 1 0 1.1 0a.55 .6 0 1 0-1.1 0zM12.55 6.7a.55 .6 0 1 0 1.1 0a.55 .6 0 1 0-1.1 0zM3.6 20.8C5 19.8 8.6 20 10.4 21.2C10.6 22.4 8.6 22.9 6.6 22.8C4.6 22.7 2.8 21.8 3.6 20.8zM20.4 20.8C19 19.8 15.4 20 13.6 21.2C13.4 22.4 15.4 22.9 17.4 22.8C19.4 22.7 21.2 21.8 20.4 20.8z'/></svg>";
const MAC_LOGO: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><path d='M12 7.6c-1.6-1-4.6-1.2-6.1 1.2-1.7 2.8-.9 7.4 1.5 10.4 1.1 1.4 2.2 1.5 3.2 1 .9-.4 1.9-.4 2.8 0 1 .5 2.1.4 3.2-1 1-1.3 1.7-2.6 2.1-3.9-2.4-1-3-4.6-.6-6.3-1.6-1.9-4.4-2.2-6.1-1.4zM12.4 6.6c-.1-2 1.3-3.7 3.3-3.9.1 2-1.4 3.7-3.3 3.9z'/></svg>";
const ANDROID_LOGO: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><path fill-rule='evenodd' d='M3.5 18a8.5 8.5 0 0 1 17 0zM8.2 12.8a1.1 1.1 0 1 0 0 2.2a1.1 1.1 0 1 0 0-2.2zM15.8 12.8a1.1 1.1 0 1 0 0 2.2a1.1 1.1 0 1 0 0-2.2z'/><path d='M6.5 6l2 3.4M17.5 6l-2 3.4' stroke='black' stroke-width='1.6' stroke-linecap='round'/></svg>";
const PITCH: f32 = ROW_H + 6.;
const ORDER_OPTION: &str = "personal-peer-order";
const TAB_OPTION: &str = "show-sessions-type";
const SHIFT: Duration = Duration::from_millis(180);
const SETTLE: Duration = Duration::from_millis(200);
/// Each tab is as wide as its label plus 8px on either side: 设备列表, 收藏, 已发现.
const TAB_W: [f32; 3] = [72., 46., 58.];
const TAB_GAP: f32 = 2.;
const TAB_SWITCH: Duration = Duration::from_millis(320);
/// How far the lists slide while one replaces the other.
const TAB_SLIDE: f32 = 28.;
const MENU_FADE_IN: Duration = Duration::from_millis(140);
const MENU_FADE_OUT: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Recent,
    Fav,
    Lan,
}

#[derive(Clone)]
struct Peer {
    id: String,
    username: String,
    hostname: String,
    platform: String,
    alias: String,
}

impl Peer {
    fn from_config(id: String, config: &PeerConfig) -> Self {
        Self {
            username: config.info.username.clone(),
            hostname: config.info.hostname.clone(),
            platform: config.info.platform.clone(),
            alias: config.options.get("alias").cloned().unwrap_or_default(),
            id,
        }
    }

    fn matches(&self, query: &str) -> bool {
        [&self.alias, &self.id, &self.username, &self.hostname]
            .iter()
            .any(|field| field.to_lowercase().contains(query))
    }
}

struct Press {
    id: String,
    y: f32,
}

#[derive(Clone, Copy)]
struct Shift {
    from: f32,
    target: f32,
    since: Instant,
    now: f32,
}

struct Drag {
    ids: Vec<String>,
    from: usize,
    to: usize,
    start_y: f32,
    start_scroll: f32,
    pointer_y: f32,
    offset: f32,
    shifts: Vec<Shift>,
    last: Instant,
    scroll_rest: f32,
}

struct Settle {
    started: Instant,
    offsets: HashMap<String, f32>,
    lifted: String,
}

pub(crate) struct PeerList {
    main: WeakEntity<MainWindow>,
    tab: Tab,
    search: Entity<InputState>,
    query: String,
    peers: Vec<Peer>,
    online: HashMap<String, bool>,
    press: Option<Press>,
    drag: Option<Drag>,
    settle: Option<Settle>,
    /// The tab switched away from, and when: the highlight slides and the lists cross-fade.
    switch: Option<(Tab, Instant)>,
    /// The rows of that tab as they were shown, with their scroll offset, while they fade out.
    leaving: (Vec<Peer>, f32),
    swallow_click: bool,
    copied: Option<String>,
    scroll: ScrollHandle,
    smooth: super::smooth_scroll::SmoothScroll,
    ticks: u32,
    discover_until: u32,
    _subscriptions: Vec<Subscription>,
}

impl PeerList {
    pub fn new(main: WeakEntity<MainWindow>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索设备"));
        let subscription = cx.subscribe(&search, |this: &mut Self, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.query = input.read(cx).value().trim().to_lowercase();
                this.settle = None;
                cx.notify();
            }
        });
        let tab = match LocalConfig::get_option(TAB_OPTION).as_str() {
            "fav" => Tab::Fav,
            "lan" => Tab::Lan,
            _ => Tab::Recent,
        };
        let mut this = Self {
            main,
            tab,
            search,
            query: String::new(),
            peers: Vec::new(),
            online: HashMap::new(),
            press: None,
            drag: None,
            settle: None,
            switch: None,
            leaving: (Vec::new(), 0.),
            swallow_click: false,
            copied: None,
            scroll: ScrollHandle::new(),
            smooth: Default::default(),
            ticks: 0,
            discover_until: 0,
            _subscriptions: vec![subscription],
        };
        if tab == Tab::Lan {
            this.discover();
        }
        this.load();
        this
    }

    fn load(&mut self) {
        self.peers = match self.tab {
            Tab::Recent => sort_by_saved_order(
                PeerConfig::peers(None)
                    .into_iter()
                    .map(|(id, _, config)| Peer::from_config(id, &config))
                    .collect(),
            ),
            Tab::Fav => ui::get_fav()
                .into_iter()
                .map(|id| Peer::from_config(id.clone(), &ui::get_peer(id)))
                .collect(),
            Tab::Lan => ui::get_lan_peers()
                .into_iter()
                .map(|mut peer| Peer {
                    id: peer.remove("id").unwrap_or_default(),
                    username: peer.remove("username").unwrap_or_default(),
                    hostname: peer.remove("hostname").unwrap_or_default(),
                    platform: peer.remove("platform").unwrap_or_default(),
                    alias: String::new(),
                })
                .collect(),
        };
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            self.load();
            cx.notify();
        }
    }

    /// Called once a second by the main window: online dots and LAN discovery results.
    pub fn tick(&mut self, cx: &mut Context<Self>) {
        if self.ticks % 30 == 0 {
            let ids: Vec<String> = self.peers.iter().map(|p| p.id.clone()).collect();
            if !ids.is_empty() {
                crate::ui::query_peer_online_states(ids.join(","));
            }
        }
        self.ticks += 1;
        let states = crate::ui::PEER_ONLINE_STATES.lock().unwrap().clone();
        if states != self.online {
            self.online = states;
            cx.notify();
        }
        if self.tab == Tab::Lan && self.ticks <= self.discover_until {
            self.reload(cx);
        }
    }

    fn discover(&mut self) {
        std::thread::spawn(|| {
            if let Err(err) = crate::lan::discover() {
                hbb_common::log::warn!("LAN discovery failed: {err}");
            }
        });
        self.discover_until = self.ticks + 5;
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == self.tab {
            return;
        }
        self.switch = Some((self.tab, Instant::now()));
        self.leaving = (self.visible().into_iter().cloned().collect(), self.scroll_y());
        self.tab = tab;
        let value = match tab {
            Tab::Recent => "",
            Tab::Fav => "fav",
            Tab::Lan => "lan",
        };
        LocalConfig::set_option(TAB_OPTION.to_owned(), value.to_owned());
        if tab == Tab::Lan {
            self.discover();
        }
        self.settle = None;
        self.load();
        self.scroll.set_offset(Point::default());
        self.smooth.sync(&self.scroll);
        cx.notify();
    }

    fn visible(&self) -> Vec<&Peer> {
        self.peers
            .iter()
            .filter(|p| self.query.is_empty() || p.matches(&self.query))
            .collect()
    }

    fn scroll_y(&self) -> f32 {
        -f32::from(self.scroll.offset().y)
    }

    fn can_reorder(&self) -> bool {
        self.tab != Tab::Lan
    }

    fn pointer_moved(&mut self, y: f32, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            let Some(press) = &self.press else { return };
            if (y - press.y).abs() < 6. || !self.can_reorder() {
                return;
            }
            let ids: Vec<String> = self.visible().iter().map(|p| p.id.clone()).collect();
            let Some(from) = ids.iter().position(|id| *id == press.id) else {
                self.press = None;
                return;
            };
            let now = Instant::now();
            let shift = Shift { from: 0., target: 0., since: now, now: 0. };
            self.settle = None;
            self.drag = Some(Drag {
                shifts: vec![shift; ids.len()],
                ids,
                from,
                to: from,
                start_y: press.y,
                start_scroll: self.scroll_y(),
                pointer_y: y,
                offset: 0.,
                last: now,
                scroll_rest: 0.,
            });
        }
        if let Some(drag) = &mut self.drag {
            drag.pointer_y = y;
        }
        self.place_drag();
        cx.notify();
    }

    /// Follows the pointer and starts the neighbours gliding into the slots they make room in.
    fn place_drag(&mut self) {
        let scroll = self.scroll_y();
        let Some(d) = &mut self.drag else { return };
        d.offset = d.pointer_y - d.start_y + scroll - d.start_scroll;
        let center = d.from as f32 * PITCH + ROW_H / 2. + d.offset;
        let to = ((center / PITCH).floor().max(0.) as usize).min(d.ids.len() - 1);
        if to == d.to {
            return;
        }
        d.to = to;
        let now = Instant::now();
        for (i, shift) in d.shifts.iter_mut().enumerate() {
            if i == d.from {
                continue;
            }
            let slot = if i > d.from && i <= to {
                i - 1
            } else if i < d.from && i >= to {
                i + 1
            } else {
                i
            };
            let target = (slot as f32 - i as f32) * PITCH;
            if target != shift.target {
                *shift = Shift { from: shift.now, target, since: now, now: shift.now };
            }
        }
    }

    /// One animation frame: neighbours ease toward their slots and the list scrolls when the
    /// pointer sits in the top or bottom edge band, faster the deeper it is.
    fn step(&mut self) -> bool {
        let now = Instant::now();
        let viewport = self.scroll.bounds();
        let max = f32::from(self.scroll.max_offset().y);
        let mut scrolled = None;
        if let Some(d) = &mut self.drag {
            for shift in &mut d.shifts {
                let progress = now.duration_since(shift.since).as_secs_f32() / SHIFT.as_secs_f32();
                shift.now = if progress >= 1. {
                    shift.target
                } else {
                    let rest = (1. - progress).powi(3);
                    shift.target + (shift.from - shift.target) * rest
                };
            }
            let dt = now.duration_since(d.last).as_secs_f32().min(0.05) * 1000.;
            d.last = now;
            let top = f32::from(viewport.top());
            let bottom = f32::from(viewport.bottom());
            if bottom > top {
                let edge = (ROW_H * 0.75).min((bottom - top) / 3.);
                let depth = if d.pointer_y < top + edge {
                    ((d.pointer_y - top - edge) / edge).max(-1.)
                } else if d.pointer_y > bottom - edge {
                    ((d.pointer_y - bottom + edge) / edge).min(1.)
                } else {
                    0.
                };
                if depth == 0. {
                    d.scroll_rest = 0.;
                } else {
                    let speed = ROW_H * 10. / 1000. * depth.abs();
                    let moved = d.scroll_rest + speed * depth * dt;
                    let current = -f32::from(self.scroll.offset().y);
                    let next = (current + moved).clamp(0., max);
                    d.scroll_rest = if next == current { 0. } else { current + moved - next };
                    if next != current {
                        scrolled = Some(next);
                    }
                }
            }
        }
        if let Some(y) = scrolled {
            let x = self.scroll.offset().x;
            self.scroll.set_offset(point(x, px(-y)));
            self.smooth.sync(&self.scroll);
            self.place_drag();
        }
        if let Some(s) = &self.settle {
            if now.duration_since(s.started) >= SETTLE {
                self.settle = None;
            }
        }
        self.drag.is_some() || self.settle.is_some()
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        self.press = None;
        let Some(d) = self.drag.take() else { return };
        self.swallow_click = true;
        let drawn: Vec<f32> = (0..d.ids.len())
            .map(|i| i as f32 * PITCH + if i == d.from { d.offset } else { d.shifts[i].now })
            .collect();
        let mut order: Vec<usize> = (0..d.ids.len()).collect();
        if d.to != d.from {
            let moved = order.remove(d.from);
            order.insert(d.to, moved);
            self.store_order(order.iter().map(|&i| d.ids[i].clone()).collect());
        }
        let offsets = order
            .iter()
            .enumerate()
            .map(|(slot, &i)| (d.ids[i].clone(), drawn[i] - slot as f32 * PITCH))
            .collect();
        self.settle = Some(Settle {
            started: Instant::now(),
            offsets,
            lifted: d.ids[d.from].clone(),
        });
        cx.notify();
    }

    /// Saves the new order. While a search filters the list, the matching rows swap places
    /// among their own slots in the full list.
    fn store_order(&mut self, visible: Vec<String>) {
        let shown: std::collections::HashSet<&String> = visible.iter().collect();
        let mut next = visible.iter();
        let ids: Vec<String> = self
            .peers
            .iter()
            .map(|p| {
                if shown.contains(&p.id) {
                    next.next().cloned().unwrap_or_default()
                } else {
                    p.id.clone()
                }
            })
            .collect();
        let mut by_id: HashMap<String, Peer> =
            self.peers.drain(..).map(|p| (p.id.clone(), p)).collect();
        self.peers = ids.iter().filter_map(|id| by_id.remove(id)).collect();
        if self.tab == Tab::Fav {
            ui::store_fav(ids);
        } else {
            LocalConfig::set_option(ORDER_OPTION.to_owned(), ids.join(","));
        }
    }

    fn settle_offset(&self, id: &str) -> f32 {
        let Some(s) = &self.settle else { return 0. };
        let progress = (s.started.elapsed().as_secs_f32() / SETTLE.as_secs_f32()).min(1.);
        s.offsets.get(id).copied().unwrap_or_default() * (1. - progress).powi(3)
    }

    fn render_row(&self, peer: &Peer, element_id: SharedString, p: Palette, lifted: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let s = self.main.upgrade().map(|m| m.read(cx).surfaces());
        let lifted_bg = s.as_ref().map(|s| s.lifted).unwrap_or(p.menu_hover);
        let hover_bg = s.as_ref().map(|s| s.hover).unwrap_or(p.soft);
        // Under a see-through row over a background image the shadow would show as a dark fill.
        let shadow = s.as_ref().is_none_or(|s| s.edge.is_none());
        let title = if peer.alias.is_empty() { format_id(&peer.id) } else { peer.alias.clone() };
        let online = self.online.get(&peer.id).copied();
        let copied = self.copied.as_deref() == Some(peer.id.as_str());
        let id = peer.id.clone();
        h_flex()
            .id(element_id)
            .h(px(ROW_H))
            .w_full()
            .flex_shrink_0()
            .pl_3()
            .pr_1()
            .gap_3()
            .rounded(px(8.))
            .border_1()
            .border_color(if lifted { p.accent } else { transparent_black() })
            .when(lifted, |this| this.bg(lifted_bg).when(shadow, |this| this.shadow_md()).cursor_grabbing())
            .when(!lifted, |this| this.hover(move |s| s.bg(hover_bg)))
            .child(
                div()
                    .relative()
                    .size(px(36.))
                    .flex_shrink_0()
                    .rounded(px(8.))
                    .bg(badge_color(&format!("{}{}", peer.id, peer.platform)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(white())
                    .child(platform_icon(&peer.platform).size(px(20.)))
                    .when_some(online, |this, online| {
                        this.child(
                            div()
                                .absolute()
                                .right(px(-3.))
                                .bottom(px(-3.))
                                .size(px(13.))
                                .rounded_full()
                                .border_2()
                                .border_color(p.bg)
                                .bg(if online { p.positive } else { p.placeholder }),
                        )
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).font_features(super::tabular_nums()).child(title))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(p.lighter_text)
                            .child(format!("{}@{}", peer.username, peer.hostname)),
                    ),
            )
            .child(
                Button::new(SharedString::from(format!("copy-{id}")))
                    .ghost()
                    .icon(path_icon(if copied { icons::CHECK } else { icons::COPY }))
                    .tooltip("复制 ID")
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _, _, cx| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
                            this.copied = Some(id.clone());
                            cx.notify();
                            cx.spawn(async move |this, cx| {
                                cx.background_executor().timer(Duration::from_millis(1200)).await;
                                this.update(cx, |this, cx| {
                                    this.copied = None;
                                    cx.notify();
                                })
                                .ok();
                            })
                            .detach();
                        }
                    })),
            )
            .child({
                let menu_peer = peer.clone();
                let list = cx.weak_entity();
                let main = self.main.clone();
                let tab = self.tab;
                let trigger = Button::new(SharedString::from(format!("menu-{id}")))
                    .ghost()
                    .ml(px(-10.))
                    .icon(path_icon(icons::MORE));
                fading_menu(format!("menu-{id}"), trigger, move |menu| {
                    peer_menu(menu, &menu_peer, tab, main.clone(), list.clone())
                })
            })
    }
}

impl Render for PeerList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.step() {
            window.request_animation_frame();
        }
        if self.smooth.step(&self.scroll) {
            window.request_animation_frame();
        }
        let Some(main) = self.main.upgrade() else {
            return div().into_any_element();
        };
        let (p, s) = {
            let main = main.read(cx);
            (main.palette(), main.surfaces())
        };
        let visible: Vec<Peer> = self.visible().into_iter().cloned().collect();
        let dragging = self.drag.as_ref().map(|d| (d.ids[d.from].clone(), d.from, d.offset));
        let settling = self.settle.as_ref().map(|s| s.lifted.clone());
        let floating_id = dragging.as_ref().map(|d| d.0.clone()).or(settling.clone());

        let mut rows = Vec::with_capacity(visible.len());
        let mut floating = None;
        for (i, peer) in visible.iter().enumerate() {
            let shift = match (&self.drag, &dragging) {
                (Some(d), Some(_)) => d.shifts.get(i).map(|s| s.now).unwrap_or_default(),
                _ => self.settle_offset(&peer.id),
            };
            let lifted = floating_id.as_deref() == Some(peer.id.as_str());
            if lifted {
                let top = i as f32 * PITCH
                    + match &dragging {
                        Some((_, _, offset)) => *offset,
                        None => shift,
                    };
                floating = Some(
                    self.render_row(peer, "peer-lifted".into(), p, true, cx)
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(top)),
                );
            }
            let id = peer.id.clone();
            rows.push(
                self.render_row(peer, SharedString::from(format!("peer-{id}")), p, false, cx)
                    .relative()
                    .top(px(if lifted { 0. } else { shift }))
                    .when(lifted, |this| this.invisible())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener({
                            let id = id.clone();
                            move |this, event: &MouseDownEvent, _, _| {
                                this.swallow_click = false;
                                this.press = Some(Press { id: id.clone(), y: f32::from(event.position.y) });
                            }
                        }),
                    )
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if std::mem::take(&mut this.swallow_click) {
                            return;
                        }
                        let double = event.click_count() >= 2;
                        let id = id.clone();
                        this.main
                            .update(cx, |main, cx| {
                                if double {
                                    main.connect_to(&id, "connect", "", window, cx);
                                } else {
                                    main.set_remote(&id, "", window, cx);
                                }
                            })
                            .ok();
                    })),
            );
        }

        let switch = self.switch.and_then(|(from, at)| {
            let t = at.elapsed().as_secs_f32() / TAB_SWITCH.as_secs_f32();
            (t < 1.).then(|| (from, 1. - (1. - t).powi(3)))
        });
        if switch.is_some() {
            window.request_animation_frame();
        } else {
            self.switch = None;
            self.leaving.0.clear();
        }
        let to = self.tab as usize as f32;
        let (from, eased) = switch.map_or((to, 1.), |(f, e)| (f as usize as f32, e));
        let tab_left = |i: f32| TAB_W[..i as usize].iter().sum::<f32>() + i * TAB_GAP;
        let lerp = |a: f32, b: f32| a + (b - a) * eased;
        let pill_left = lerp(tab_left(from), tab_left(to));
        let pill_w = lerp(TAB_W[from as usize], TAB_W[to as usize]);
        let dir = (to - from).signum();
        let leaving: Vec<AnyElement> = if switch.is_some() {
            self.leaving
                .0
                .iter()
                .map(|peer| {
                    self.render_row(peer, SharedString::from(format!("leaving-{}", peer.id)), p, false, cx)
                        .into_any_element()
                })
                .collect()
        } else {
            Vec::new()
        };

        let tab_button = |tab: Tab, label: String, cx: &mut Context<Self>| {
            let active = self.tab == tab;
            div()
                .id(SharedString::from(format!("tab-{label}")))
                .w(px(TAB_W[tab as usize]))
                .flex()
                .justify_center()
                .py_1()
                .rounded(px(7.))
                .text_color(if active { p.text } else { p.lighter_text })
                .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .when(!active, |this| this.cursor_pointer().hover(|s| s.text_color(p.text)))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)))
        };

        let empty = visible.is_empty();
        let empty_text = if !self.query.is_empty() {
            "未找到匹配的设备"
        } else {
            match self.tab {
                Tab::Recent => "暂无连接记录",
                Tab::Fav => "暂无收藏设备",
                Tab::Lan => "未发现局域网设备",
            }
        };
        let capture = self.press.is_some() || self.drag.is_some();
        let entity = cx.weak_entity();

        v_flex()
            .size_full()
            .p_3()
            .gap_2()
            .rounded(px(10.))
            .bg(s.card)
            .border_1()
            .border_color(s.edge.unwrap_or(p.border))
            .when(s.edge.is_none(), |this| this.shadow_xs())
            .child(
                h_flex()
                    .gap(px(16.))
                    .child(
                        h_flex()
                            .relative()
                            .flex_shrink_0()
                            .gap(px(TAB_GAP))
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(px(pill_left))
                                    .w(px(pill_w))
                                    .rounded(px(7.))
                                    .bg(s.control),
                            )
                            .child(tab_button(Tab::Recent, "设备列表".to_owned(), cx))
                            .child(tab_button(Tab::Fav, translate("Favorites"), cx))
                            .child(tab_button(Tab::Lan, translate("Discovered"), cx)),
                    )
                    .child(
                        div().ml_auto().flex_1().min_w(px(120.)).max_w(px(180.)).child(
                            Input::new(&self.search)
                                .text_size(px(13.))
                                .prefix(path_icon(icons::SEARCH).size(px(14.)))
                                .cleanable(true),
                        ),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    // Takes in the card's 12px padding on the right, for the scrollbar.
                    .mr(px(-12.))
                    .overflow_hidden()
                    .when(!leaving.is_empty(), |this| {
                        this.child(
                            v_flex()
                                .absolute()
                                .w_full()
                                .pr(px(12.))
                                .top(px(-self.leaving.1))
                                .left(px(-eased * dir * TAB_SLIDE))
                                .opacity((1. - eased * 1.6).max(0.))
                                .gap(px(PITCH - ROW_H))
                                .children(leaving),
                        )
                    })
                    .child(v_flex().size_full().relative().left(px((1. - eased) * dir * TAB_SLIDE)).opacity(eased).child(if empty {
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .pr(px(12.))
                    .text_color(p.lighter_text)
                    .child(path_icon(icons::EMPTY).size(px(32.)))
                    .child(empty_text)
                    .into_any_element()
            } else {
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("peer-scroll")
                            .size_full()
                            .pr(px(12.))
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(
                                v_flex()
                                    .relative()
                                    .gap(px(PITCH - ROW_H))
                                    .children(rows)
                                    .children(floating),
                            ),
                    )
                    .vertical_scrollbar(&self.smooth.bar(&self.scroll))
                    .into_any_element()
            })),
            )
            .when(capture, |this| {
                // Pointer moves and the release are followed window-wide while a row is held.
                this.child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, window, _| {
                            let moves = entity.clone();
                            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                                if phase != DispatchPhase::Bubble {
                                    return;
                                }
                                moves
                                    .update(cx, |this, cx| {
                                        if event.pressed_button == Some(MouseButton::Left) {
                                            this.pointer_moved(f32::from(event.position.y), cx);
                                        } else {
                                            this.release(cx);
                                        }
                                    })
                                    .ok();
                            });
                            let ups = entity.clone();
                            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                                    ups.update(cx, |this, cx| this.release(cx)).ok();
                                }
                            });
                        },
                    )
                    .absolute()
                    .size_0(),
                )
            })
            .into_any_element()
    }
}

/// Devices the user has ordered by dragging keep that order; ones never ordered (new since)
/// stay on top in recent-first order.
fn sort_by_saved_order(peers: Vec<Peer>) -> Vec<Peer> {
    let order = LocalConfig::get_option(ORDER_OPTION);
    if order.is_empty() {
        return peers;
    }
    let rank: HashMap<&str, usize> = order.split(',').enumerate().map(|(i, id)| (id, i)).collect();
    let (mut known, fresh): (Vec<Peer>, Vec<Peer>) =
        peers.into_iter().partition(|p| rank.contains_key(p.id.as_str()));
    known.sort_by_key(|p| rank[p.id.as_str()]);
    fresh.into_iter().chain(known).collect()
}

/// The per-device menu (`#remote-context` in src/ui/ab.tis).
#[derive(Default)]
struct MenuFade {
    menu: Option<Entity<PopupMenu>>,
    closing: bool,
}

/// `dropdown_menu_with_anchor` with a fade on open and close. The component library's dropdown
/// shows and removes its menu in a single frame, so this keeps the menu mounted while it fades
/// out and only then dismisses the popover.
fn fading_menu(
    id: String,
    trigger: Button,
    builder: impl Fn(PopupMenu) -> PopupMenu + 'static,
) -> component::popover::Popover {
    let builder = std::rc::Rc::new(builder);
    let key = SharedString::from(id);
    component::popover::Popover::new(SharedString::from(format!("popover:{key}")))
        .appearance(false)
        .overlay_closable(false)
        .anchor(Anchor::TopRight)
        .trigger(trigger)
        .content(move |_, window, cx| {
            let fade = window.use_keyed_state(key.clone(), cx, |_, _| MenuFade::default());
            let menu = match fade.read(cx).menu.clone() {
                Some(menu) => menu,
                None => {
                    let builder = builder.clone();
                    let menu = PopupMenu::build(window, cx, move |menu, _, _| builder(menu));
                    fade.update(cx, |fade, _| {
                        fade.menu = Some(menu.clone());
                        fade.closing = false;
                    });
                    menu.focus_handle(cx).focus(window, cx);
                    let popover = cx.entity().downgrade();
                    let weak_fade = fade.downgrade();
                    window
                        .subscribe(&menu, cx, move |_, _: &DismissEvent, window, cx| {
                            let started = weak_fade
                                .update(cx, |fade, _| !std::mem::replace(&mut fade.closing, true))
                                .unwrap_or(false);
                            if !started {
                                return;
                            }
                            popover.update(cx, |_, cx| cx.notify()).ok();
                            let (popover, weak_fade) = (popover.clone(), weak_fade.clone());
                            window
                                .spawn(cx, async move |cx| {
                                    cx.background_executor().timer(MENU_FADE_OUT).await;
                                    cx.update(|window, cx| {
                                        popover.update(cx, |state, cx| state.dismiss(window, cx)).ok();
                                        weak_fade
                                            .update(cx, |fade, _| {
                                                fade.menu = None;
                                                fade.closing = false;
                                            })
                                            .ok();
                                    })
                                    .ok();
                                })
                                .detach();
                        })
                        .detach();
                    menu
                }
            };
            let body = div().child(menu);
            if fade.read(cx).closing {
                body.with_animation(
                    "menu-fade-out",
                    Animation::new(MENU_FADE_OUT).with_easing(ease_in_out),
                    |body, delta| body.opacity(1. - delta),
                )
                .into_any_element()
            } else {
                body.with_animation(
                    "menu-fade-in",
                    Animation::new(MENU_FADE_IN).with_easing(ease_in_out),
                    |body, delta| body.opacity(delta),
                )
                .into_any_element()
            }
        })
}

fn peer_menu(
    menu: PopupMenu,
    peer: &Peer,
    tab: Tab,
    main: WeakEntity<MainWindow>,
    list: WeakEntity<PeerList>,
) -> PopupMenu {
    let id = peer.id.clone();
    let connect = |label: String, kind: &'static str| {
        let (main, id) = (main.clone(), id.clone());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            main.update(cx, |main, cx| main.connect_to(&id, kind, "", window, cx)).ok();
        })
    };
    let reload = {
        let list = list.clone();
        move |cx: &mut App| {
            list.update(cx, |list, cx| list.reload(cx)).ok();
        }
    };
    let connect_label = if peer.alias.is_empty() {
        translate("Connect")
    } else {
        format!("{} {}", translate("Connect"), id)
    };
    let relay = ui::get_peer_option(id.clone(), "force-always-relay".to_owned()) == "Y";
    let rdp = matches!(peer.platform.as_str(), "Windows" | "Linux");
    let mut menu = menu
        .item(connect(connect_label, "connect"))
        .item(connect(translate("Transfer file"), "file-transfer"))
        .item({
            let id = id.clone();
            PopupMenuItem::new(translate("Always connect via relay"))
                .checked(relay)
                .on_click(move |_, _, _| {
                    let value = if relay { "" } else { "Y" };
                    ui::set_peer_option(id.clone(), "force-always-relay".to_owned(), value.to_owned());
                })
        });
    if rdp {
        menu = menu.item(connect("RDP".to_owned(), "rdp"));
    }
    menu = menu
        .item({
            let id = id.clone();
            PopupMenuItem::new(translate("WOL")).on_click(move |_, window, cx| {
                let known = hbb_common::config::LanPeers::load()
                    .peers
                    .iter()
                    .any(|peer| peer.id == id && peer.ip_mac.values().any(|mac| !mac.is_empty()));
                let text = if known {
                    crate::lan::send_wol(id.clone());
                    "已发送唤醒信号。对方需要在同一局域网，并已开启网络唤醒。"
                } else {
                    "还不知道这台设备的网卡地址。请在它开机时打开一次「已发现」列表，之后再试。"
                };
                super::dialogs::message(window, cx, &translate("WOL"), text);
            })
        })
        .separator();
    if tab != Tab::Lan {
        let (id, alias, reload) = (id.clone(), peer.alias.clone(), reload.clone());
        menu = menu.item(PopupMenuItem::new(translate("Rename")).on_click(move |_, window, cx| {
            super::dialogs::rename_peer(window, cx, id.clone(), alias.clone(), reload.clone())
        }));
    }
    if tab != Tab::Fav {
        let (id, reload) = (id.clone(), reload.clone());
        menu = menu.item(PopupMenuItem::new(translate("Remove")).on_click(move |_, _, cx| {
            if tab == Tab::Lan {
                ui::remove_discovered(id.clone());
            } else {
                PeerConfig::remove(&id);
            }
            reload(cx);
        }));
    }
    #[cfg(windows)]
    {
        let id = id.clone();
        menu = menu.item(
            PopupMenuItem::new(translate("Create desktop shortcut"))
                .on_click(move |_, window, cx| {
                    let text = match crate::platform::windows::create_personal_peer_shortcut(&id) {
                        Ok(()) => "已在桌面创建快捷方式".to_owned(),
                        Err(err) => format!("没有创建成功：{err}"),
                    };
                    super::dialogs::message(window, cx, &translate("Create desktop shortcut"), &text);
                }),
        );
    }
    if ui::peer_has_password(id.clone()) {
        let id = id.clone();
        menu = menu.item(
            PopupMenuItem::new(translate("Forget Password"))
                .on_click(move |_, _, _| ui::forget_password(id.clone())),
        );
    }
    if tab != Tab::Lan {
        let favs = ui::get_fav();
        let in_fav = favs.contains(&id);
        let label = if in_fav { "Remove from Favorites" } else { "Add to Favorites" };
        menu = menu.item(PopupMenuItem::new(translate(label)).on_click(move |_, _, cx| {
            let mut favs = ui::get_fav();
            if in_fav {
                favs.retain(|f| *f != id);
            } else if !favs.contains(&id) {
                favs.insert(0, id.clone());
            }
            ui::store_fav(favs);
            reload(cx);
        }));
    }
    menu
}

fn platform_icon(platform: &str) -> Icon {
    let svg = match platform {
        "Windows" => WINDOWS_LOGO,
        "Linux" => LINUX_LOGO,
        "Mac OS" => MAC_LOGO,
        "Android" => ANDROID_LOGO,
        _ => return path_icon(icons::DISPLAY),
    };
    Icon::empty().data(svg.as_bytes())
}
