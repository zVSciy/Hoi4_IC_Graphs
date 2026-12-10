//! The main window: title bar, sidebar navigation, pages, status bar, log
//! drawer and toasts.

use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, Context, ElementId, Entity, ExternalPaths, FontWeight, ScrollStrategy,
    SharedString, Subscription, UniformListScrollHandle, Window, WindowControlArea, div,
    prelude::*, px, uniform_list,
};

use super::{
    anim::{self, Tween},
    icons::Icon,
    pages::{
        charts::ChartsPage, library::LibraryPage, live::LivePage, rankings::RankingsPage,
        settings::SettingsPage, theatre::TheatrePage,
    },
    state::{AppEvent, AppState, Page, ToastKind},
    theme,
    widgets::{self, Dropdown, DropdownSelected, button},
};
use crate::{
    inject::{self, DllKind},
    logging,
};

const NAV_ITEM: f32 = 40.;
const NAV_GAP: f32 = 4.;
const TOAST_LIFETIME: Duration = Duration::from_secs(5);
const LOG_HEIGHT: f32 = 220.;

struct Toast {
    id: u64,
    kind: ToastKind,
    message: SharedString,
}

pub struct Shell {
    state: Entity<AppState>,
    page: Page,
    /// Position of the sidebar marker, in nav items.
    marker: Tween,
    theatre: Entity<TheatrePage>,
    charts: Entity<ChartsPage>,
    live: Entity<LivePage>,
    library: Entity<LibraryPage>,
    rankings: Entity<RankingsPage>,
    settings: Entity<SettingsPage>,
    version: Entity<Dropdown>,
    show_log: bool,
    /// Height of the log drawer; glides open and closed.
    log_height: Tween,
    log_scroll: UniformListScrollHandle,
    log_seen: u64,
    toasts: Vec<Toast>,
    toast_serial: u64,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theatre = cx.new(|cx| TheatrePage::new(state.clone(), window, cx));
        let charts = cx.new(|cx| ChartsPage::new(state.clone(), cx));
        let live = cx.new(|cx| LivePage::new(state.clone(), cx));
        let library = cx.new(|cx| LibraryPage::new(state.clone(), window, cx));
        let rankings = cx.new(|cx| RankingsPage::new(state.clone(), cx));
        let settings = cx.new(|cx| SettingsPage::new(state.clone(), window, cx));
        let version = cx.new(|_| Dropdown::new("dll-version", px(176.)).placeholder("No DLL"));

        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.observe(&charts, |_, _, cx| cx.notify()),
            cx.subscribe(&state, |this, _, event: &AppEvent, cx| match event {
                AppEvent::OpenGraph(_) => this.navigate(Page::Charts, cx),
                AppEvent::Navigate(page) => this.navigate(*page, cx),
                AppEvent::Toast(kind, message) => this.push_toast(*kind, message.clone(), cx),
            }),
            cx.subscribe(&version, |this, _, DropdownSelected(i), cx| {
                this.state.update(cx, |s, cx| s.set_version(*i, cx));
            }),
        ];

        // Closing the window stops live monitoring (storing its last data)
        // and writes the settings.
        let on_close = state.clone();
        window.on_window_should_close(cx, move |_, cx| {
            on_close.update(cx, |s, cx| {
                s.stop_live(cx);
                s.persist_changes();
            });
            true
        });

        Self {
            state,
            page: Page::Theatre,
            marker: Tween::new(0.0),
            theatre,
            charts,
            live,
            library,
            rankings,
            settings,
            version,
            show_log: false,
            log_height: Tween::new(0.0),
            log_scroll: UniformListScrollHandle::new(),
            log_seen: 0,
            toasts: Vec::new(),
            toast_serial: 0,
            _subscriptions: subscriptions,
        }
    }

    fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if page == self.page {
            return;
        }
        self.page = page;
        let index = Page::ALL.iter().position(|p| *p == page).unwrap_or(0);
        self.marker.set(index as f32, anim::MEDIUM);
        if page == Page::Library {
            self.state.update(cx, |s, _| s.refresh_library());
        }
        cx.notify();
    }

    fn push_toast(&mut self, kind: ToastKind, message: SharedString, cx: &mut Context<Self>) {
        self.toast_serial += 1;
        let id = self.toast_serial;
        self.toasts.push(Toast { id, kind, message });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_LIFETIME).await;
            let _ = this.update(cx, |this, cx| {
                this.toasts.retain(|t| t.id != id);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // ----- chrome --------------------------------------------------------------

    fn title_bar(&self, window: &mut Window) -> impl IntoElement {
        let caption =
            |id: &'static str, glyph: &'static str, area: WindowControlArea, close: bool| {
                div()
                    .id(id)
                    .w(px(46.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(theme::CAPTION_ICONS)
                    .text_size(px(10.))
                    .text_color(theme::text_muted())
                    .window_control_area(area)
                    .hover(move |s| {
                        if close {
                            s.bg(gpui::rgb(0xc42b1c)).text_color(gpui::white())
                        } else {
                            s.bg(theme::hover()).text_color(theme::text())
                        }
                    })
                    .child(glyph)
            };
        let maximize = if window.is_maximized() {
            "\u{E923}"
        } else {
            "\u{E922}"
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(36.))
            .bg(theme::ink())
            .border_b_1()
            .border_color(theme::line())
            .child(
                div()
                    .id("drag-area")
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl_3()
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .size(px(20.))
                            .rounded(px(5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(theme::accent())
                            .child(Icon::Factory.el(px(12.), theme::on_accent())),
                    )
                    .child(
                        div()
                            .font_family(theme::DISPLAY)
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .child("HOI4 IC Graphs"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_faint())
                            .child(format!("/  {}", self.page.title())),
                    ),
            )
            .child(caption("min", "\u{E921}", WindowControlArea::Min, false))
            .child(caption("max", maximize, WindowControlArea::Max, false))
            .child(caption("close", "\u{E8BB}", WindowControlArea::Close, true))
    }

    fn sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let marker_y = self.marker.tick(window) * (NAV_ITEM + NAV_GAP);
        let state = self.state.read(cx);
        let monitoring = state.live.is_monitoring();
        let chart_count = self.charts.read(cx).count();
        let library_count = state.library_games.len();

        let items = Page::ALL.iter().map(|&page| {
            let active = page == self.page;
            let icon = match page {
                Page::Theatre => Icon::Map,
                Page::Charts => Icon::ChartLine,
                Page::Live => Icon::Activity,
                Page::Library => Icon::Archive,
                Page::Rankings => Icon::BarChart,
                Page::Settings => Icon::Sliders,
            };
            let trailing: Option<gpui::AnyElement> = match page {
                Page::Charts if chart_count > 0 => Some(
                    widgets::badge(chart_count.to_string(), theme::accent_text())
                        .with_animation(
                            ElementId::from(("chart-count", chart_count)),
                            Animation::new(anim::MEDIUM),
                            |this, t| {
                                let t = anim::ease_out_back(t);
                                this.opacity(t.min(1.)).mr(px(8. * (1. - t)))
                            },
                        )
                        .into_any_element(),
                ),
                Page::Live if monitoring => {
                    Some(widgets::pulse_dot("nav-live", theme::danger()).into_any_element())
                }
                Page::Library if library_count > 0 => Some(
                    widgets::badge(library_count.to_string(), theme::text_faint())
                        .into_any_element(),
                ),
                _ => None,
            };
            div()
                .id(ElementId::from(("nav", page as usize)))
                .flex()
                .items_center()
                .gap_3()
                .h(px(NAV_ITEM))
                .px_3()
                .rounded_md()
                .cursor_pointer()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active {
                    theme::text()
                } else {
                    theme::text_muted()
                })
                .when(!active, |this| {
                    this.hover(|s| s.bg(theme::raised()).text_color(theme::text()))
                })
                .child(icon.el(
                    px(17.),
                    if active {
                        theme::accent_text()
                    } else {
                        theme::text_faint()
                    },
                ))
                .child(div().flex_1().child(page.title()))
                .children(trailing)
                .on_click(cx.listener(move |this, _, _, cx| this.navigate(page, cx)))
        });

        div()
            .w(px(232.))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::ink())
            .border_r_1()
            .border_color(theme::line())
            .child(
                div()
                    .px_3()
                    .pt_4()
                    .pb_2()
                    .child(widgets::label("Navigation")),
            )
            .child(
                div()
                    .relative()
                    .px_2()
                    .child(
                        // The marker glides to the active page.
                        div()
                            .absolute()
                            .left(px(8.))
                            .right(px(8.))
                            .top(px(marker_y))
                            .h(px(NAV_ITEM))
                            .rounded_md()
                            .bg(theme::accent().opacity(0.1))
                            .border_1()
                            .border_color(theme::accent().opacity(0.25))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(-1.))
                                    .top(px(10.))
                                    .w(px(3.))
                                    .h(px(20.))
                                    .rounded_full()
                                    .bg(theme::accent()),
                            ),
                    )
                    .child(div().flex().flex_col().gap(px(NAV_GAP)).children(items)),
            )
            .child(div().flex_1())
            .child(self.game_card(cx))
    }

    /// Game status, DLL version and the data collection button.
    fn game_card(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let options: Vec<SharedString> = state
            .versions
            .iter()
            .map(|v| inject::version_label(v).to_owned().into())
            .collect();
        let selected = (!options.is_empty()).then_some(state.version);
        self.version
            .update(cx, |d, cx| d.set(options, selected, cx));
        let state = self.state.read(cx);

        let (dot, line, color): (gpui::AnyElement, String, gpui::Hsla) =
            if !state.settings.watch_game {
                (
                    widgets::dot(theme::text_faint()).into_any_element(),
                    "Game watching is off".into(),
                    theme::text_faint(),
                )
            } else {
                match (&state.automation.game, &state.automation.dll) {
                    (None, _) => (
                        widgets::dot(theme::text_faint()).into_any_element(),
                        "HOI4 is not running".into(),
                        theme::text_faint(),
                    ),
                    (Some(game), Some(_)) => {
                        let version = game.version.as_deref().unwrap_or("?");
                        let text = match state.automation.inject_at {
                            Some(at) => format!(
                                "HOI4 {version} · collecting in {} s",
                                at.saturating_duration_since(Instant::now()).as_secs()
                            ),
                            None => format!("HOI4 {version} is running"),
                        };
                        (
                            widgets::pulse_dot("game-dot", theme::success()).into_any_element(),
                            text,
                            theme::success(),
                        )
                    }
                    (Some(game), None) => (
                        widgets::dot(theme::danger()).into_any_element(),
                        format!("No DLL for HOI4 {}", game.version.as_deref().unwrap_or("?")),
                        theme::danger(),
                    ),
                }
            };
        let injecting = state.injecting;
        let admin = state.admin_menu;
        let (collect, attach) = (self.state.clone(), self.state.clone());
        div()
            .m_2()
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .rounded_lg()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::line())
            .child(widgets::label("HOI4 integration"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.))
                    .text_color(color)
                    .child(dot)
                    .child(div().truncate().child(line)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child("DLL"),
                    )
                    .child(self.version.clone()),
            )
            .child(
                button(
                    "collect",
                    if injecting {
                        "Attaching…"
                    } else {
                        "Start data collection"
                    },
                )
                .icon(Icon::Play)
                .primary()
                .full_width()
                .disabled(injecting)
                .on_click(move |_, _, cx| {
                    collect.update(cx, |s, cx| s.inject(DllKind::DataCollection, None, cx))
                }),
            )
            .when(admin, |this| {
                this.child(
                    button("admin", "Attach admin menu")
                        .compact()
                        .full_width()
                        .disabled(injecting)
                        .on_click(move |_, _, cx| {
                            attach.update(cx, |s, cx| s.inject(DllKind::AdminMenu, None, cx))
                        }),
                )
            })
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let status = state.status.clone();
        let serial = state.status_serial;
        let update = state.update.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .h(px(30.))
            .px_3()
            .bg(theme::ink())
            .border_t_1()
            .border_color(theme::line())
            .child(
                div().flex_1().min_w(px(0.)).overflow_hidden().child(
                    div()
                        .relative()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(status)
                        // Each new message slides up into place.
                        .with_animation(
                            ElementId::from(("status", serial)),
                            Animation::new(anim::MEDIUM).with_easing(anim::ease_out_cubic),
                            |this, t| this.opacity(t).top(px(8. * (1. - t))),
                        ),
                ),
            )
            .when_some(update, |this, update| {
                let url = update.url.clone();
                this.child(
                    div()
                        .id("update-link")
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor_pointer()
                        .text_size(px(12.))
                        .text_color(theme::accent_text())
                        .hover(|s| s.text_color(theme::text()))
                        .child(Icon::Download.el(px(13.), theme::accent_text()))
                        .child(format!("Download {}", update.tag))
                        .on_click(move |_, _, _| {
                            let _ = open::that_detached(&url);
                        }),
                )
            })
            .child(
                button("toggle-log", if self.show_log { "Hide log" } else { "Log" })
                    .icon(Icon::Terminal)
                    .compact()
                    .ghost()
                    .selected(self.show_log)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_log = !this.show_log;
                        let target = if this.show_log { LOG_HEIGHT } else { 0.0 };
                        this.log_height.set(target, anim::MEDIUM);
                        cx.notify();
                    })),
            )
    }

    fn log_drawer(&mut self, height: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let count = logging::lines().map_or(0, |l| l.len());
        let log_gen = self.state.read(cx).log_gen;
        if log_gen != self.log_seen && count > 0 {
            self.log_seen = log_gen;
            self.log_scroll
                .scroll_to_item(count - 1, ScrollStrategy::Bottom);
        }
        div()
            .flex()
            .flex_col()
            .flex_none()
            .h(px(height))
            .bg(theme::ink())
            .border_t_1()
            .border_color(theme::line())
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .h(px(28.))
                    .child(widgets::label(format!("Log · {count} lines"))),
            )
            .child(
                uniform_list("log-lines", count, |range, _, _| {
                    // Copy the rows out so the lock is not held while drawing.
                    let rows: Vec<String> = logging::lines()
                        .map(|lines| {
                            lines
                                .range(range.start..range.end.min(lines.len()))
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                    rows.into_iter()
                        .map(|row| {
                            let color = if row.contains("ERROR") {
                                theme::danger()
                            } else if row.contains("WARN") {
                                theme::warning()
                            } else {
                                theme::text_muted()
                            };
                            div()
                                .px_3()
                                .h(px(18.))
                                .whitespace_nowrap()
                                .font_family(theme::MONO)
                                .text_size(px(12.))
                                .text_color(color)
                                .child(row)
                        })
                        .collect()
                })
                .track_scroll(self.log_scroll.clone())
                .flex_1(),
            )
    }

    fn toasts(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .top(px(48.))
            .right(px(16.))
            .w(px(360.))
            .flex()
            .flex_col()
            .gap_2()
            .children(self.toasts.iter().map(|toast| {
                let (icon, color) = match toast.kind {
                    ToastKind::Info => (Icon::Info, theme::info()),
                    ToastKind::Success => (Icon::Check, theme::success()),
                    ToastKind::Error => (Icon::Alert, theme::danger()),
                };
                let id = toast.id;
                div()
                    .id(ElementId::from(("toast", id)))
                    .relative()
                    .flex()
                    .items_start()
                    .gap_3()
                    .p_3()
                    .rounded_lg()
                    .bg(theme::overlay())
                    .border_1()
                    .border_color(color.opacity(0.4))
                    .shadow_lg()
                    .cursor_pointer()
                    .overflow_hidden()
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .bottom_0()
                            .w(px(3.))
                            .bg(color),
                    )
                    .child(icon.el(px(16.), color))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(13.))
                            .text_color(theme::text())
                            .child(toast.message.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.toasts.retain(|t| t.id != id);
                        cx.notify();
                    }))
                    // Slide in from the right edge.
                    .with_animation(
                        ElementId::from(("toast-in", id)),
                        Animation::new(anim::MEDIUM),
                        |this, t| {
                            let t = anim::ease_out_back(t);
                            this.opacity(t.min(1.)).left(px(48. * (1. - t)))
                        },
                    )
            }))
    }

    fn page(&self) -> gpui::AnyElement {
        match self.page {
            Page::Theatre => self.theatre.clone().into_any_element(),
            Page::Charts => self.charts.clone().into_any_element(),
            Page::Live => self.live.clone().into_any_element(),
            Page::Library => self.library.clone().into_any_element(),
            Page::Rankings => self.rankings.clone().into_any_element(),
            Page::Settings => self.settings.clone().into_any_element(),
        }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let log_height = self.log_height.tick(window);
        div()
            .id("shell")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme::surface().blend(theme::ink().opacity(0.5)))
            .font_family(theme::BODY)
            .text_color(theme::text())
            .child(self.title_bar(window))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .child(self.sidebar(window, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .flex()
                            .flex_col()
                            .bg(gpui::linear_gradient(
                                180.,
                                gpui::linear_color_stop(theme::ink(), 0.),
                                gpui::linear_color_stop(theme::surface().opacity(0.6), 1.),
                            ))
                            .child(
                                // Pages fade and rise in when switched.
                                div().flex_1().min_h(px(0.)).child(widgets::rise_in(
                                    ElementId::from(("page", self.page as usize)),
                                    self.page(),
                                )),
                            )
                            .when(log_height >= 0.5, |this| {
                                this.child(self.log_drawer(log_height, cx))
                            }),
                    ),
            )
            .child(self.status_bar(cx))
            .child(self.toasts(cx))
            .child(
                // Visible only while files are dragged over the window.
                div()
                    .id("drop-overlay")
                    .absolute()
                    .top(px(36.))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.)
                    .drag_over::<ExternalPaths>(|style, _, _, _| {
                        style
                            .opacity(1.)
                            .bg(theme::ink().opacity(0.85))
                            .border_2()
                            .border_color(theme::accent())
                    })
                    .on_drop(move |paths: &ExternalPaths, _, cx| {
                        let paths = paths.paths().to_vec();
                        state.update(cx, |s, cx| s.handle_dropped(&paths, cx));
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_3()
                            .child(Icon::Upload.el(px(44.), theme::accent_text()))
                            .child(
                                div()
                                    .font_family(theme::DISPLAY)
                                    .text_size(px(22.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::text())
                                    .child("Drop data files to load them"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(theme::text_muted())
                                    .child("One file fills the next free slot; two fill both."),
                            ),
                    ),
            )
    }
}
