//! Rankings: every nation on one date, ordered by output, with world share.

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt, Bounds, Context, ElementId, Entity, FontWeight, MouseButton, Pixels,
    Point, SharedString, Subscription, Window, canvas, div, prelude::*, px, relative,
};

use crate::{
    analysis::{factions, rankings},
    data::{Dataset, Metric},
    ui::{
        anim, axis,
        icons::Icon,
        state::AppState,
        theme,
        widgets::{self, Dropdown, DropdownSelected, icon_button},
    },
};

/// Which values are ranked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Measure {
    One(Metric),
    /// Military + naval + civilian.
    All,
}

impl Measure {
    fn label(self) -> &'static str {
        match self {
            Self::One(metric) => metric.label(),
            Self::All => "All (MIL + NAV + CIV)",
        }
    }

    fn metrics(self) -> &'static [Metric] {
        match self {
            Self::One(Metric::Mil) => &[Metric::Mil],
            Self::One(Metric::Nav) => &[Metric::Nav],
            Self::One(Metric::Civ) => &[Metric::Civ],
            Self::All => &Metric::ALL,
        }
    }
}

pub struct RankingsPage {
    state: Entity<AppState>,
    source: usize,
    measure: Measure,
    /// Running total up to the date instead of that day's value.
    cumulative: bool,
    /// Index into the dataset's dates; `None` follows the latest date.
    day: Option<usize>,
    smoothing: u32,
    source_dropdown: Entity<Dropdown>,
    measure_dropdown: Entity<Dropdown>,
    /// Measures offered by the current source (for the dropdown).
    measures: Vec<Measure>,
    slider: Rc<Cell<Option<Bounds<Pixels>>>>,
    scrubbing: bool,
    _subscriptions: Vec<Subscription>,
}

impl RankingsPage {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let source_dropdown =
            cx.new(|_| Dropdown::new("rank-source", px(220.)).placeholder("No data"));
        let measure_dropdown = cx.new(|_| Dropdown::new("rank-measure", px(200.)));
        let smoothing = state.read(cx).settings.smoothing_days.max(1);
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&source_dropdown, |this, _, DropdownSelected(i), cx| {
                this.source = *i;
                this.day = None;
                cx.notify();
            }),
            cx.subscribe(&measure_dropdown, |this, _, DropdownSelected(i), cx| {
                if let Some(m) = this.measures.get(*i) {
                    this.measure = *m;
                }
                cx.notify();
            }),
        ];
        Self {
            state,
            source: 0,
            measure: Measure::One(Metric::Mil),
            cumulative: false,
            day: None,
            smoothing,
            source_dropdown,
            measure_dropdown,
            measures: Vec::new(),
            slider: Rc::default(),
            scrubbing: false,
            _subscriptions: subscriptions,
        }
    }

    fn scrub(&mut self, position: Point<Pixels>, last: usize, cx: &mut Context<Self>) {
        let Some(bounds) = self.slider.get() else {
            return;
        };
        let t = ((position.x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
        let day = (t * last as f32).round() as usize;
        self.day = (day != last).then_some(day);
        cx.notify();
    }

    fn step_day(&mut self, delta: isize, last: usize, cx: &mut Context<Self>) {
        let day = self.day.unwrap_or(last) as isize + delta;
        let day = day.clamp(0, last as isize) as usize;
        self.day = (day != last).then_some(day);
        cx.notify();
    }

    fn controls(&self, dataset: &Dataset, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let e2 = entity.clone();
        widgets::card()
            .p_4()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .flex_wrap()
                    .child(self.source_dropdown.clone())
                    .child(self.measure_dropdown.clone())
                    .child(widgets::segmented(
                        "rank-mode",
                        &["On that day".into(), "Total so far".into()],
                        usize::from(self.cumulative),
                        move |i, _, cx| {
                            entity.update(cx, |this, cx| {
                                this.cumulative = i == 1;
                                cx.notify();
                            })
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .when(self.cumulative, |this| this.opacity(0.45))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme::text_muted())
                                    .child("Average over"),
                            )
                            .child(widgets::stepper(
                                "rank-smoothing",
                                self.smoothing,
                                1,
                                365,
                                1,
                                " d",
                                self.cumulative,
                                move |v, _, cx| {
                                    e2.update(cx, |this, cx| {
                                        this.smoothing = v;
                                        cx.notify();
                                    })
                                },
                            )),
                    ),
            )
            .child(self.slider(dataset, cx))
    }

    fn slider(&self, dataset: &Dataset, cx: &mut Context<Self>) -> impl IntoElement {
        let last = dataset.dates().len().saturating_sub(1);
        let day = self.day.unwrap_or(last).min(last);
        let fraction = if last == 0 {
            1.0
        } else {
            day as f32 / last as f32
        };
        let date = dataset
            .dates()
            .get(day)
            .map_or("-".to_owned(), ToString::to_string);
        let bounds = self.slider.clone();
        let following = self.day.is_none();
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                icon_button("day-prev", Icon::ChevronLeft)
                    .compact()
                    .disabled(day == 0)
                    .on_click(cx.listener(move |this, _, _, cx| this.step_day(-1, last, cx))),
            )
            .child(
                div()
                    .id("day-slider")
                    .relative()
                    .flex_1()
                    .h(px(24.))
                    .cursor_pointer()
                    .child(
                        canvas(move |b, _, _| bounds.set(Some(b)), |_, _, _, _| {})
                            .absolute()
                            .size_full(),
                    )
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(10.))
                            .h(px(4.))
                            .rounded_full()
                            .bg(theme::line_strong())
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(fraction))
                                    .rounded_full()
                                    .bg(theme::accent()),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(4.))
                            .left(relative(fraction))
                            .ml(px(-8.))
                            .size(px(16.))
                            .rounded_full()
                            .bg(theme::accent())
                            .border_2()
                            .border_color(theme::ink())
                            .shadow_md(),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                            this.scrubbing = true;
                            this.scrub(e.position, last, cx);
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, e: &gpui::MouseMoveEvent, _, cx| {
                        if this.scrubbing && e.pressed_button == Some(MouseButton::Left) {
                            this.scrub(e.position, last, cx);
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.scrubbing = false),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.scrubbing = false),
                    ),
            )
            .child(
                icon_button("day-next", Icon::ChevronRight)
                    .compact()
                    .disabled(day >= last)
                    .on_click(cx.listener(move |this, _, _, cx| this.step_day(1, last, cx))),
            )
            .child(
                div()
                    .w(px(130.))
                    .font_family(theme::DISPLAY)
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::accent_text())
                    .child(date),
            )
            .child(
                widgets::button("day-latest", "Latest")
                    .compact()
                    .selected(following)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.day = None;
                        cx.notify();
                    })),
            )
    }

    fn table(&self, dataset: &Dataset, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let labels = state.labels();
        let last = dataset.dates().len().saturating_sub(1);
        let day = self.day.unwrap_or(last).min(last);
        let window = if self.cumulative {
            0
        } else {
            self.smoothing.max(1) as usize
        };
        let ranked = rankings::rank(dataset, self.measure.metrics(), day, window);
        let world: f64 = ranked.iter().map(|r| r.value).sum();
        let top = ranked
            .first()
            .map_or(1.0, |r| r.value)
            .max(f64::MIN_POSITIVE);
        // Bars regrow when what is ranked changes (not while scrubbing dates).
        let key = format!("{}-{:?}-{}", self.source, self.measure, self.cumulative);

        let rows = ranked.iter().enumerate().map(|(i, r)| {
            let tag = dataset.tags()[r.row];
            let name = labels.name(tag);
            let color = theme::series(if labels.stable_colors {
                factions::stable_color(tag)
            } else {
                0
            });
            let fraction = (r.value / top) as f32;
            let delay = 0.02 * i.min(25) as f32;
            let total = anim::SLOW.as_secs_f32() + delay;
            let easing = move |t: f32| {
                anim::ease_out_cubic(
                    ((t * total - delay) / anim::SLOW.as_secs_f32()).clamp(0.0, 1.0),
                )
            };
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .h(px(34.))
                .border_b_1()
                .border_color(theme::line())
                .hover(|s| s.bg(theme::raised()))
                .child(
                    div()
                        .w(px(32.))
                        .font_family(theme::DISPLAY)
                        .text_size(px(14.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if i < 3 {
                            theme::accent_text()
                        } else {
                            theme::text_faint()
                        })
                        .child(format!("{}", i + 1)),
                )
                .child(
                    div()
                        .w(px(44.))
                        .font_family(theme::MONO)
                        .text_size(px(12.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color)
                        .child(tag.to_string()),
                )
                .child(
                    div()
                        .w(px(200.))
                        .truncate()
                        .text_size(px(13.))
                        .text_color(theme::text())
                        .child(if name == tag.to_string() {
                            String::new()
                        } else {
                            name
                        }),
                )
                .child(
                    div()
                        .w(px(90.))
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(state.grouping.group_name(tag).to_owned()),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(10.))
                        .rounded_full()
                        .bg(theme::ink())
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(color)
                                .w(relative(fraction))
                                .with_animation(
                                    ElementId::from((
                                        SharedString::from(format!("{key}-{tag}")),
                                        i,
                                    )),
                                    Animation::new(Duration::from_secs_f32(total))
                                        .with_easing(easing),
                                    move |this, t| this.w(relative(fraction * t)),
                                ),
                        ),
                )
                .child(
                    div()
                        .w(px(96.))
                        .flex()
                        .justify_end()
                        .font_family(theme::MONO)
                        .text_size(px(12.))
                        .text_color(theme::text())
                        .child(axis::format_value(r.value)),
                )
                .child(
                    div()
                        .w(px(60.))
                        .flex()
                        .justify_end()
                        .font_family(theme::MONO)
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(format!("{:.1}%", r.share)),
                )
        });

        widgets::card()
            .flex_1()
            .min_h(px(0.))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .h(px(36.))
                    .border_b_1()
                    .border_color(theme::line())
                    .child(widgets::label(format!("{} nations", ranked.len())))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(widgets::label("World total"))
                            .child(
                                div()
                                    .font_family(theme::DISPLAY)
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text())
                                    .child(axis::format_value(world)),
                            ),
                    ),
            )
            .child(
                div()
                    .id("rank-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .children(rows),
            )
    }
}

impl Render for RankingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sources = self.state.read(cx).ranking_sources();
        let header = widgets::page_title(
            "Rankings",
            "Every nation on one date, ordered by output, with its share of the world.",
        );
        if sources.is_empty() {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .gap_4()
                .p_6()
                .child(header)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .child(Icon::BarChart.el(px(48.), theme::line_strong()))
                        .child(
                            div()
                                .font_family(theme::DISPLAY)
                                .text_size(px(18.))
                                .text_color(theme::text_muted())
                                .child("Nothing to rank yet"),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::text_faint())
                                .child("Load a data file, start live monitoring, or tick a library game."),
                        ),
                )
                .into_any_element();
        }
        self.source = self.source.min(sources.len() - 1);
        let dataset = sources[self.source].1.clone();
        self.measures = Metric::ALL
            .into_iter()
            .filter(|&m| dataset.has_metric(m))
            .map(Measure::One)
            .chain([Measure::All])
            .collect();
        if !self.measures.contains(&self.measure) {
            self.measure = self.measures[0];
        }
        let source_names: Vec<SharedString> =
            sources.iter().map(|(n, _)| n.clone().into()).collect();
        let source = self.source;
        self.source_dropdown
            .update(cx, |d, cx| d.set(source_names, Some(source), cx));
        let measure_names: Vec<SharedString> =
            self.measures.iter().map(|m| m.label().into()).collect();
        let measure = self.measures.iter().position(|m| *m == self.measure);
        self.measure_dropdown
            .update(cx, |d, cx| d.set(measure_names, measure, cx));

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .child(header)
            .child(self.controls(&dataset, cx))
            .child(self.table(&dataset, cx))
            .into_any_element()
    }
}
