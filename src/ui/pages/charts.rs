//! Charts: every generated graph as a tab.

use std::sync::Arc;

use gpui::{
    Animation, AnimationExt, Context, ElementId, Entity, FontWeight, Subscription, Window, div,
    prelude::*, px,
};

use crate::{
    analysis::GraphData,
    ui::{
        anim,
        chart::{ChartView, ViewOptions},
        icons::Icon,
        state::{AppEvent, AppState, Page},
        theme,
        widgets::{self, button},
    },
};

pub struct ChartsPage {
    state: Entity<AppState>,
    tabs: Vec<(u64, Entity<ChartView>)>,
    active: usize,
    serial: u64,
    _subscriptions: Vec<Subscription>,
}

impl ChartsPage {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![cx.subscribe(&state, |this, _, event: &AppEvent, cx| {
            if let AppEvent::OpenGraph(graph) = event {
                this.open(graph.clone(), cx);
            }
        })];
        Self {
            state,
            tabs: Vec::new(),
            active: 0,
            serial: 0,
            _subscriptions: subscriptions,
        }
    }

    pub fn count(&self) -> usize {
        self.tabs.len()
    }

    fn open(&mut self, graph: Arc<GraphData>, cx: &mut Context<Self>) {
        self.serial += 1;
        let view = ViewOptions {
            smoothing: self.state.read(cx).settings.smoothing_days,
            share: false,
        };
        let serial = self.serial;
        let chart = cx.new(|_| ChartView::new(serial, graph, view));
        self.tabs.push((serial, chart));
        self.active = self.tabs.len() - 1;
        cx.notify();
    }

    fn close(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.tabs.len() {
            self.tabs.remove(index);
            if self.active >= index && self.active > 0 {
                self.active -= 1;
            }
            cx.notify();
        }
    }

    fn tab_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("chart-tabs")
            .flex()
            .gap_1()
            .overflow_x_scroll()
            .children(self.tabs.iter().enumerate().map(|(i, (serial, chart))| {
                let active = i == self.active;
                let title = chart.read(cx).title();
                div()
                    .id(ElementId::from(("chart-tab", *serial)))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .h(px(32.))
                    .pl_3()
                    .pr_1()
                    .rounded_md()
                    .cursor_pointer()
                    .border_1()
                    .border_color(if active {
                        theme::accent().opacity(0.5)
                    } else {
                        theme::line()
                    })
                    .bg(if active {
                        theme::accent().opacity(0.1)
                    } else {
                        theme::surface()
                    })
                    .hover(|s| s.bg(theme::raised()))
                    .child(Icon::ChartLine.el(
                        px(14.),
                        if active {
                            theme::accent_text()
                        } else {
                            theme::text_faint()
                        },
                    ))
                    .child(
                        div()
                            .max_w(px(260.))
                            .truncate()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(if active {
                                theme::text()
                            } else {
                                theme::text_muted()
                            })
                            .child(title),
                    )
                    .child(
                        widgets::icon_button(ElementId::from(("close-tab", *serial)), Icon::X)
                            .compact()
                            .tooltip("Close graph")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.close(i, cx);
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active = i;
                        cx.notify();
                    }))
                    // New tabs slide in.
                    .with_animation(
                        ElementId::from(("chart-tab-in", *serial)),
                        Animation::new(anim::MEDIUM).with_easing(anim::ease_out_cubic),
                        |this, t| this.opacity(t).ml(px(-16. * (1. - t))),
                    )
            }))
    }
}

impl Render for ChartsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let content: gpui::AnyElement = match self.tabs.get(self.active) {
            Some((serial, chart)) => {
                widgets::rise_in(ElementId::from(("chart-body", *serial)), chart.clone())
                    .into_any_element()
            }
            None => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(Icon::ChartLine.el(px(48.), theme::line_strong()))
                .child(
                    div()
                        .font_family(theme::DISPLAY)
                        .text_size(px(18.))
                        .text_color(theme::text_muted())
                        .child("No graphs yet"),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme::text_faint())
                        .child("Pick nations in the Theatre and generate a graph; it opens here."),
                )
                .child(
                    button("goto-theatre", "Go to Theatre")
                        .icon(Icon::Map)
                        .primary()
                        .on_click(move |_, _, cx| {
                            state.update(cx, |_, cx| cx.emit(AppEvent::Navigate(Page::Theatre)))
                        }),
                )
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
                    .gap_6()
                    .child(widgets::page_title(
                        "Charts",
                        "Daily and cumulative industrial output.",
                    ))
                    .child(div().flex_1().min_w(px(0.)).child(self.tab_strip(cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .child(content),
            )
    }
}
