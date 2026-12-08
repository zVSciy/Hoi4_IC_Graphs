//! Live: graphs that follow the data file while the game writes it.

use std::sync::Arc;

use gpui::{
    Animation, AnimationExt, Context, ElementId, Entity, FontWeight, Hsla, SharedString,
    Subscription, Window, div, prelude::*, px,
};

use crate::{
    data::Metric,
    ui::{
        anim, axis,
        chart::{ChartView, ViewOptions},
        icons::Icon,
        state::{AppState, file_name},
        theme,
        widgets::{self, button},
    },
};

pub struct LivePage {
    state: Entity<AppState>,
    chart: Option<Entity<ChartView>>,
    /// (data generation, selection generation) the chart was built from.
    built_for: Option<(u64, u64)>,
    _subscriptions: Vec<Subscription>,
}

impl LivePage {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![cx.observe(&state, |this, _, cx| {
            this.sync_chart(cx);
            cx.notify();
        })];
        Self {
            state,
            chart: None,
            built_for: None,
            _subscriptions: subscriptions,
        }
    }

    /// Rebuilds the graph when new data arrives or the selection changes.
    fn sync_chart(&mut self, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        let key = (state.live.data_gen, state.selection_gen);
        if self.built_for == Some(key) || state.live.data.is_none() {
            return;
        }
        self.built_for = Some(key);
        let Some(graph) = state.live_graph().map(Arc::new) else {
            return;
        };
        let smoothing = state.settings.smoothing_days;
        match &self.chart {
            Some(chart) => chart.update(cx, |chart, cx| chart.replace_graph(graph, cx)),
            None => {
                self.chart = Some(cx.new(|_| {
                    ChartView::new(
                        0,
                        graph,
                        ViewOptions {
                            smoothing,
                            share: false,
                        },
                    )
                }))
            }
        }
    }

    fn controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let monitoring = state.live.is_monitoring();
        let file = state.live_file().map_or_else(
            || {
                if monitoring {
                    "Waiting for the game's output file…".to_owned()
                } else {
                    "No file: load Data File 1".to_owned()
                }
            },
            |p| file_name(&p),
        );
        let (start, stop, refresh, interval) = (
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
            self.state.clone(),
        );
        widgets::card()
            .p_4()
            .flex_row()
            .items_center()
            .gap_4()
            .child(if monitoring {
                button("live-stop", "Stop monitoring")
                    .icon(Icon::Stop)
                    .danger()
                    .on_click(move |_, _, cx| stop.update(cx, |s, cx| s.stop_live(cx)))
            } else {
                button("live-start", "Start monitoring")
                    .icon(Icon::Play)
                    .primary()
                    .on_click(move |_, _, cx| start.update(cx, |s, cx| s.start_live(cx)))
            })
            .child(
                button("live-refresh", "Refresh now")
                    .icon(Icon::Refresh)
                    .disabled(!monitoring)
                    .on_click(move |_, _, cx| refresh.update(cx, |s, _| s.live_refresh_now())),
            )
            .child(div().w(px(1.)).h(px(28.)).bg(theme::line()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child("Check every"),
                    )
                    .child(widgets::stepper(
                        "live-interval",
                        state.live.interval_secs,
                        1,
                        3600,
                        1,
                        " s",
                        monitoring,
                        move |v, _, cx| interval.update(cx, |s, cx| s.set_live_interval(v, cx)),
                    )),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(widgets::label("Following"))
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(12.))
                            .text_color(theme::text())
                            .child(file),
                    ),
            )
    }

    fn tiles(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let mut tiles: Vec<(SharedString, String, Hsla)> = Vec::new();
        match &state.live.data {
            Some(data) => {
                tiles.push((
                    "Latest date".into(),
                    data.dates()
                        .last()
                        .map_or("-".to_owned(), ToString::to_string),
                    theme::accent_text(),
                ));
                tiles.push((
                    "Days recorded".into(),
                    data.dates().len().to_string(),
                    theme::text(),
                ));
                tiles.push((
                    "Nations".into(),
                    data.tags().len().to_string(),
                    theme::text(),
                ));
                for metric in Metric::ALL.into_iter().filter(|&m| data.has_metric(m)) {
                    tiles.push((
                        format!("{} IC today", metric.token()).into(),
                        axis::compact(data.latest_total(metric)),
                        match metric {
                            Metric::Mil => theme::group_color(0, ""),
                            Metric::Nav => theme::info(),
                            Metric::Civ => theme::success(),
                        },
                    ));
                }
            }
            None => {
                tiles.push(("Latest date".into(), "-".into(), theme::text_faint()));
                tiles.push(("Days recorded".into(), "-".into(), theme::text_faint()));
                tiles.push(("Nations".into(), "-".into(), theme::text_faint()));
            }
        }
        div()
            .flex()
            .gap_3()
            .children(
                tiles
                    .into_iter()
                    .enumerate()
                    .map(|(i, (title, value, color))| {
                        widgets::card()
                            .flex_1()
                            .min_w(px(0.))
                            .px_4()
                            .py_3()
                            .gap_1()
                            .child(widgets::label(title))
                            .child(
                                div()
                                    .id(ElementId::from((SharedString::from(value.clone()), i)))
                                    .font_family(theme::DISPLAY)
                                    .text_size(px(24.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(color)
                                    .truncate()
                                    .child(value.clone())
                                    // A changed value rises into place.
                                    .with_animation(
                                        ElementId::from((SharedString::from(value), 100 + i)),
                                        Animation::new(anim::MEDIUM)
                                            .with_easing(anim::ease_out_cubic),
                                        |this, t| this.opacity(t).mt(px(6. * (1. - t))),
                                    ),
                            )
                    }),
            )
    }
}

impl Render for LivePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_chart(cx);
        let state = self.state.read(cx);
        let monitoring = state.live.is_monitoring();
        let status = state.live.status.clone();
        let updated = state.live.updated_at.clone();
        let body: gpui::AnyElement = match &self.chart {
            Some(chart) => div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                .child(chart.clone())
                .into_any_element(),
            None => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(Icon::Activity.el(px(48.), theme::line_strong()))
                .child(
                    div()
                        .font_family(theme::DISPLAY)
                        .text_size(px(18.))
                        .text_color(theme::text_muted())
                        .child(if monitoring {
                            "Waiting for data…"
                        } else {
                            "Not monitoring"
                        }),
                )
                .child(
                    div()
                        .max_w(px(460.))
                        .text_center()
                        .text_size(px(13.))
                        .text_color(theme::text_faint())
                        .child(
                            "Start monitoring to watch the game's output file. Graphs show the \
                             selected nations, or the ten biggest producers.",
                        ),
                )
                .when(monitoring, |this| {
                    this.child(
                        div()
                            .w(px(220.))
                            .child(widgets::sweep_bar("live-wait", theme::accent())),
                    )
                })
                .into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .child(widgets::page_title(
                        "Live",
                        "Real-time graphs while HOI4 writes its data.",
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child(if monitoring {
                                widgets::pulse_dot("live-dot", theme::danger()).into_any_element()
                            } else {
                                widgets::dot(theme::text_faint()).into_any_element()
                            })
                            .child(
                                div()
                                    .font_family(theme::DISPLAY)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if monitoring {
                                        theme::danger()
                                    } else {
                                        theme::text_faint()
                                    })
                                    .child(if monitoring { "LIVE" } else { "IDLE" }),
                            )
                            .child(status)
                            .when_some(updated, |this, t| {
                                this.child(
                                    div()
                                        .text_color(theme::text_faint())
                                        .child(format!("· updated {t}")),
                                )
                            }),
                    ),
            )
            .child(self.controls(cx))
            .child(self.tiles(cx))
            .child(body)
    }
}
