//! Interactive daily + cumulative IC chart with export actions.
//!
//! Both plots share the x range (zoom with the wheel, drag to pan,
//! double-click to reset) and the hover cursor. Lines draw themselves in from
//! the left when a graph opens or its metric / mode changes, and the y axis
//! glides to its new range when series are hidden or the view is zoomed.

use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{
    Animation, AnimationExt, App, AppContext, Bounds, ContentMask, Context, CursorStyle, ElementId,
    FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, PathBuilder, Pixels, Point,
    ScrollWheelEvent, SharedString, TextRun, Window, canvas, div, fill, point, prelude::*, px,
    quad, size,
};

use super::{
    anim::{self, Tween},
    axis, capture, dialogs,
    icons::Icon,
    theme,
    widgets::{self, icon_button},
};
use crate::{
    analysis::{self, GraphData},
    data::{Day, Metric},
    export,
};

/// How a chart presents its data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewOptions {
    /// Rolling average over this many days for the daily plot (0/1 = off).
    pub smoothing: u32,
    /// Show each series as a percentage of all visible series.
    pub share: bool,
}

const SMOOTHING: [u32; 5] = [0, 7, 14, 30, 90];
/// Plot margins: room for the axis labels.
const MARGIN_LEFT: f32 = 54.;
const MARGIN_RIGHT: f32 = 14.;
const MARGIN_TOP: f32 = 10.;
const MARGIN_BOTTOM: f32 = 24.;
/// Tooltip rows before "and N more".
const TOOLTIP_ROWS: usize = 12;

struct PreparedSeries {
    name: SharedString,
    color: usize,
    /// One value per x, for the daily and the cumulative plot.
    values: [Vec<f64>; 2],
}

/// Series converted for drawing, rebuilt when the metric or view changes.
struct Prepared {
    xs: Vec<f64>,
    series: Vec<PreparedSeries>,
    relative: bool,
    share: bool,
}

impl Prepared {
    fn new(graph: &GraphData, metric: Metric, view: ViewOptions, hidden: &[bool]) -> Self {
        let series = graph.series(metric);
        let daily: Vec<Vec<f64>> = series
            .iter()
            .map(|s| analysis::rolling_mean(&s.daily, view.smoothing as usize))
            .collect();
        let cumulative: Vec<Vec<f64>> = series.iter().map(|s| s.cumulative.clone()).collect();
        let (daily, cumulative) = if view.share {
            let visible: Vec<bool> = (0..series.len())
                .map(|i| !hidden.get(i).copied().unwrap_or(false))
                .collect();
            let rows = |values: &[Vec<f64>]| {
                let refs: Vec<&[f64]> = values.iter().map(Vec::as_slice).collect();
                analysis::shares(&refs, &visible)
            };
            (rows(&daily), rows(&cumulative))
        } else {
            (daily, cumulative)
        };
        Self {
            xs: graph.dates.iter().map(|d| d.as_f64()).collect(),
            series: series
                .iter()
                .zip(daily.into_iter().zip(cumulative))
                .map(|(s, (d, c))| PreparedSeries {
                    name: s.name.clone().into(),
                    color: s.color,
                    values: [d, c],
                })
                .collect(),
            relative: graph.relative,
            share: view.share,
        }
    }

    fn full_range(&self) -> (f64, f64) {
        match (self.xs.first(), self.xs.last()) {
            (Some(&a), Some(&b)) if b > a => (a, b),
            (Some(&a), _) => (a - 1.0, a + 1.0),
            _ => (0.0, 1.0),
        }
    }

    /// Indices of the points within `range`, plus one on each side.
    fn visible(&self, range: (f64, f64)) -> std::ops::Range<usize> {
        let lo = self.xs.partition_point(|&x| x < range.0).saturating_sub(1);
        let hi = (self.xs.partition_point(|&x| x <= range.1) + 1).min(self.xs.len());
        lo..hi.max(lo)
    }

    fn nearest(&self, x: f64) -> Option<usize> {
        if self.xs.is_empty() {
            return None;
        }
        let i = self.xs.partition_point(|&v| v < x);
        Some(match i {
            0 => 0,
            i if i >= self.xs.len() => self.xs.len() - 1,
            i if (self.xs[i] - x).abs() < (x - self.xs[i - 1]).abs() => i,
            i => i - 1,
        })
    }

    fn max_in(&self, plot: usize, range: (f64, f64), hidden: &[bool]) -> f64 {
        let span = self.visible(range);
        self.series
            .iter()
            .enumerate()
            .filter(|(i, _)| !hidden.get(*i).copied().unwrap_or(false))
            .flat_map(|(_, s)| s.values[plot][span.clone()].iter().copied())
            .fold(0.0, f64::max)
    }

    fn format_x(&self, x: f64) -> String {
        if self.relative {
            format!("Day {}", x.round())
        } else {
            Day::from_f64(x.round()).to_string()
        }
    }
}

#[derive(Clone, Copy)]
struct Hover {
    x: f64,
    plot: usize,
    position: Point<Pixels>,
}

struct Drag {
    start: Pixels,
    range: (f64, f64),
}

/// Where the plots were laid out in the last frame.
#[derive(Default)]
struct Geometry {
    /// Whole canvas of each plot.
    canvas: [Option<Bounds<Pixels>>; 2],
    /// The data area inside the margins.
    plot: [Option<Bounds<Pixels>>; 2],
    /// Legend and plots together, for PNG export.
    area: Option<Bounds<Pixels>>,
}

pub struct ChartView {
    serial: u64,
    graph: Arc<GraphData>,
    /// Metrics that have data (older DataCollection versions write no `CIV`).
    metrics: Vec<Metric>,
    tab: Metric,
    view: ViewOptions,
    hidden: Vec<bool>,
    prepared: Rc<Prepared>,
    built_for: (Metric, ViewOptions, Vec<bool>),
    /// Zoomed x range; `None` shows everything.
    x_range: Option<(f64, f64)>,
    hover: Option<Hover>,
    hovered_series: Option<usize>,
    drag: Option<Drag>,
    reveal: Tween,
    y_max: [Tween; 2],
    y_ready: bool,
    geometry: Rc<RefCell<Geometry>>,
    notice: Option<(SharedString, u64)>,
    temp_files: Vec<PathBuf>,
}

impl ChartView {
    pub fn new(serial: u64, graph: Arc<GraphData>, view: ViewOptions) -> Self {
        let metrics = metrics_of(&graph);
        let tab = metrics[0];
        let hidden = vec![false; graph.len()];
        let prepared = Rc::new(Prepared::new(&graph, tab, view, &hidden));
        let mut reveal = Tween::new(0.0);
        reveal.replay(0.0, 1.0, anim::SLOW);
        Self {
            serial,
            graph,
            metrics,
            tab,
            view,
            built_for: (tab, view, hidden.clone()),
            hidden,
            prepared,
            x_range: None,
            hover: None,
            hovered_series: None,
            drag: None,
            reveal,
            y_max: [Tween::new(1.0), Tween::new(1.0)],
            y_ready: false,
            geometry: Rc::default(),
            notice: None,
            temp_files: Vec::new(),
        }
    }

    /// Short name for the graph's tab.
    pub fn title(&self) -> SharedString {
        let suffix = self.graph.title_suffix.as_str();
        match suffix {
            " (File 1)" => "Nations · File 1".into(),
            " - Combined Groups (File 1)" => "Factions · File 1".into(),
            " - Country Comparison" => "Nations · File 1 vs 2".into(),
            " - Group Comparison" => "Factions · File 1 vs 2".into(),
            " - Live" => "Live".into(),
            _ => match suffix.trim_start_matches(" - ").trim() {
                "" => "IC graph".into(),
                other => other
                    .replace("Library Comparison (", "Library · ")
                    .trim_end_matches(')')
                    .to_owned()
                    .into(),
            },
        }
    }

    /// Swaps in new data (live updates), keeping tab, zoom and per-series
    /// visibility (matched by name).
    pub fn replace_graph(&mut self, graph: Arc<GraphData>, cx: &mut Context<Self>) {
        let hidden_names: Vec<&str> = self
            .graph
            .names()
            .zip(&self.hidden)
            .filter_map(|(name, &hidden)| hidden.then_some(name))
            .collect();
        let hidden = graph
            .names()
            .map(|name| hidden_names.contains(&name))
            .collect();
        self.hidden = hidden;
        self.metrics = metrics_of(&graph);
        if !self.metrics.contains(&self.tab) {
            self.tab = self.metrics[0];
        }
        self.graph = graph;
        self.rebuild();
        cx.notify();
    }

    fn rebuild(&mut self) {
        self.hidden.resize(self.graph.len(), false);
        self.prepared = Rc::new(Prepared::new(
            &self.graph,
            self.tab,
            self.view,
            &self.hidden,
        ));
        self.built_for = (self.tab, self.view, self.hidden.clone());
    }

    /// Rebuilds if the view changed (or, in share view, which series are
    /// visible, since shares are among the visible ones).
    fn refresh(&mut self) {
        let (tab, view, hidden) = &self.built_for;
        if *tab != self.tab || *view != self.view || (self.view.share && *hidden != self.hidden) {
            self.rebuild();
        }
    }

    fn range(&self) -> (f64, f64) {
        self.x_range.unwrap_or_else(|| self.prepared.full_range())
    }

    // ----- interaction ---------------------------------------------------------

    fn set_tab(&mut self, metric: Metric, cx: &mut Context<Self>) {
        if metric != self.tab {
            self.tab = metric;
            self.reveal.replay(0.0, 1.0, anim::SLOW);
            cx.notify();
        }
    }

    fn set_share(&mut self, share: bool, cx: &mut Context<Self>) {
        if share != self.view.share {
            self.view.share = share;
            self.reveal.replay(0.0, 1.0, anim::SLOW);
            cx.notify();
        }
    }

    fn set_smoothing(&mut self, days: u32, cx: &mut Context<Self>) {
        self.view.smoothing = days;
        cx.notify();
    }

    fn toggle_series(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(h) = self.hidden.get_mut(i) {
            *h = !*h;
        }
        cx.notify();
    }

    fn set_all_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        self.hidden.fill(hidden);
        cx.notify();
    }

    /// Data x under a window position, for plot `plot`.
    fn x_at(&self, plot: usize, position: Point<Pixels>) -> Option<f64> {
        let bounds = self.geometry.borrow().plot[plot]?;
        let t = f64::from((position.x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
        let (a, b) = self.range();
        Some(a + (b - a) * t)
    }

    fn mouse_move(&mut self, plot: usize, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if let Some(drag) = &self.drag {
            let width = self.geometry.borrow().plot[plot].map(|b| b.size.width);
            if let Some(width) = width.filter(|w| *w > px(1.)) {
                let (a, b) = drag.range;
                let shift = f64::from((event.position.x - drag.start) / width) * (b - a);
                self.x_range = Some(self.clamp_range((a - shift, b - shift)));
            }
        }
        self.hover = self.x_at(plot, event.position).map(|x| Hover {
            x,
            plot,
            position: event.position,
        });
        cx.notify();
    }

    fn mouse_down(&mut self, plot: usize, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count >= 2 {
            self.x_range = None;
            self.drag = None;
        } else if self.x_range.is_some() {
            self.drag = Some(Drag {
                start: event.position.x,
                range: self.range(),
            });
        }
        let _ = plot;
        cx.notify();
    }

    fn scroll(&mut self, plot: usize, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let Some(center) = self.x_at(plot, event.position) else {
            return;
        };
        let dy = f32::from(event.delta.pixel_delta(px(20.)).y);
        if dy.abs() < f32::EPSILON {
            return;
        }
        let factor = f64::from((-dy / 300.0).exp());
        let (a, b) = self.range();
        let (full_a, full_b) = self.prepared.full_range();
        let min_span = (full_b - full_a).min(14.0);
        let span = ((b - a) * factor).clamp(min_span, full_b - full_a);
        let ratio = (center - a) / (b - a);
        let new_a = center - span * ratio;
        let range = self.clamp_range((new_a, new_a + span));
        self.x_range = (range != (full_a, full_b)).then_some(range);
        cx.stop_propagation();
        cx.notify();
    }

    /// Shifts a range back inside the data without changing its width.
    fn clamp_range(&self, (a, b): (f64, f64)) -> (f64, f64) {
        let (full_a, full_b) = self.prepared.full_range();
        let span = (b - a).min(full_b - full_a);
        let a = a.clamp(full_a, full_b - span);
        (a, a + span)
    }

    // ----- export --------------------------------------------------------------

    fn set_notice(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        let message = message.into();
        log::info!("{message}");
        let serial = self.notice.as_ref().map_or(0, |(_, s)| s + 1);
        self.notice = Some((message, serial));
        cx.notify();
    }

    fn html(&self) -> String {
        export::html::render(&self.graph, &self.metrics, self.tab, &self.hidden)
    }

    /// Asks for a path in the background, then writes `contents` there.
    fn save_text(
        &mut self,
        filter: &'static str,
        extension: &'static str,
        stem: &'static str,
        contents: String,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let path = cx
                .background_spawn(async move { dialogs::save_file(filter, extension, stem) })
                .await;
            let Some(path) = path else { return };
            let message = match std::fs::write(&path, contents) {
                Ok(()) => format!("Saved {}", path.display()),
                Err(err) => format!("Could not save: {err}"),
            };
            let _ = this.update(cx, |this, cx| this.set_notice(message, cx));
        })
        .detach();
    }

    fn save_png(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(area) = self.geometry.borrow().area else {
            return;
        };
        let image = match capture::capture(window, area) {
            Ok(image) => image,
            Err(err) => return self.set_notice(format!("PNG export failed: {err}"), cx),
        };
        let stem = self.tab.file_stem();
        cx.spawn(async move |this, cx| {
            let message = cx
                .background_spawn(async move {
                    let path = dialogs::save_file("PNG image", "png", stem)?;
                    Some(match export::save_png(&image, &path) {
                        Ok(()) => format!("Saved {}", path.display()),
                        Err(err) => format!("PNG export failed: {err}"),
                    })
                })
                .await;
            if let Some(message) = message {
                let _ = this.update(cx, |this, cx| this.set_notice(message, cx));
            }
        })
        .detach();
    }

    fn open_in_browser(&mut self, cx: &mut Context<Self>) {
        let stem = format!("graph{}", self.serial);
        match export::open_in_browser(&self.html(), &stem) {
            Ok(path) => {
                if !self.temp_files.contains(&path) {
                    self.temp_files.push(path);
                }
                self.set_notice("Opened in your browser", cx);
            }
            Err(err) => self.set_notice(format!("Could not open the browser: {err}"), cx),
        }
    }

    // ----- rendering -----------------------------------------------------------

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let metric_labels: Vec<SharedString> = self
            .metrics
            .iter()
            .map(|m| SharedString::from(m.label()))
            .collect();
        let metrics = self.metrics.clone();
        let tab_index = self
            .metrics
            .iter()
            .position(|m| *m == self.tab)
            .unwrap_or(0);
        let smoothing_labels: Vec<SharedString> = SMOOTHING
            .iter()
            .map(|&d| {
                if d <= 1 {
                    "Raw".into()
                } else {
                    format!("{d}d").into()
                }
            })
            .collect();
        let smoothing_index = SMOOTHING
            .iter()
            .position(|&d| d == self.view.smoothing)
            .unwrap_or(0);
        let entity = cx.entity();
        let (e1, e2, e3) = (entity.clone(), entity.clone(), entity.clone());
        let zoomed = self.x_range.is_some();

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(widgets::segmented(
                "metric",
                &metric_labels,
                tab_index,
                move |i, _, cx| e1.update(cx, |this, cx| this.set_tab(metrics[i], cx)),
            ))
            .child(
                div()
                    .id("smoothing")
                    .tooltip(widgets::Tooltip::text(
                        "Rolling average of the daily values; hides day-to-day noise",
                    ))
                    .child(widgets::segmented(
                        "smooth",
                        &smoothing_labels,
                        smoothing_index,
                        move |i, _, cx| {
                            e2.update(cx, |this, cx| this.set_smoothing(SMOOTHING[i], cx))
                        },
                    )),
            )
            .child(
                div()
                    .id("share")
                    .tooltip(widgets::Tooltip::text(
                        "Share %: each series as a percentage of all visible series, e.g. \
                         the Axis vs Allies balance",
                    ))
                    .child(widgets::segmented(
                        "mode",
                        &["Values".into(), "Share %".into()],
                        usize::from(self.view.share),
                        move |i, _, cx| e3.update(cx, |this, cx| this.set_share(i == 1, cx)),
                    )),
            )
            .when(zoomed, |this| {
                this.child(
                    widgets::button("reset-zoom", "Reset zoom")
                        .icon(Icon::Refresh)
                        .compact()
                        .ghost()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.x_range = None;
                            cx.notify();
                        })),
                )
            })
            .child(div().flex_1())
            .when_some(self.notice.clone(), |this, (notice, serial)| {
                this.child(
                    div()
                        .max_w(px(320.))
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(notice)
                        .with_animation(
                            ElementId::from(("notice", serial)),
                            Animation::new(anim::MEDIUM).with_easing(anim::ease_out_cubic),
                            |this, t| this.opacity(t),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(
                        icon_button("export-html", Icon::Code)
                            .tooltip("Export HTML: interactive page with every tab")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let html = this.html();
                                this.save_text("HTML page", "html", "hoi4_ic_graphs", html, cx);
                            })),
                    )
                    .child(
                        icon_button("export-csv", Icon::Table)
                            .tooltip("Export CSV: raw daily and cumulative values")
                            .on_click(cx.listener(|this, _, _, cx| {
                                let csv = export::csv::render(&this.graph, &this.metrics);
                                this.save_text("CSV table", "csv", "hoi4_ic_data", csv, cx);
                            })),
                    )
                    .child(
                        icon_button("export-png", Icon::Image)
                            .tooltip("Save PNG: image of the legend and both plots")
                            .on_click(cx.listener(|this, _, window, cx| this.save_png(window, cx))),
                    )
                    .child(
                        icon_button("open-browser", Icon::External)
                            .tooltip("Open in browser")
                            .on_click(cx.listener(|this, _, _, cx| this.open_in_browser(cx))),
                    ),
            )
    }

    fn legend(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let chips = self
            .prepared
            .series
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let hidden = self.hidden.get(i).copied().unwrap_or(false);
                let color = theme::series(s.color);
                let hovered = self.hovered_series == Some(i);
                div()
                    .id(ElementId::from(("legend", i)))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(24.))
                    .px(px(8.))
                    .rounded_full()
                    .border_1()
                    .cursor_pointer()
                    .border_color(if hidden {
                        theme::line()
                    } else if hovered {
                        color
                    } else {
                        color.opacity(0.35)
                    })
                    .bg(if hidden {
                        gpui::transparent_black()
                    } else {
                        color.opacity(if hovered { 0.18 } else { 0.08 })
                    })
                    .child(div().w(px(10.)).h(px(3.)).rounded_full().bg(if hidden {
                        theme::text_faint()
                    } else {
                        color
                    }))
                    .child(
                        div()
                            .text_size(px(12.))
                            .whitespace_nowrap()
                            .text_color(if hidden {
                                theme::text_faint()
                            } else {
                                theme::text()
                            })
                            .when(hidden, |this| this.line_through())
                            .child(s.name.clone()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_series(i, cx)))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            this.hovered_series = Some(i);
                        } else if this.hovered_series == Some(i) {
                            this.hovered_series = None;
                        }
                        cx.notify();
                    }))
            })
            .collect::<Vec<_>>();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(
                widgets::button("show-all", "All")
                    .compact()
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.set_all_hidden(false, cx))),
            )
            .child(
                widgets::button("hide-all", "None")
                    .compact()
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.set_all_hidden(true, cx))),
            )
            .child(div().w(px(1.)).h(px(18.)).bg(theme::line()))
            .children(chips)
    }

    fn plot(&self, plot: usize, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let label = self.tab.label();
        let share = self.view.share;
        let title = if plot == 0 {
            let smoothing = if self.view.smoothing > 1 {
                format!(" · {}-day average", self.view.smoothing)
            } else {
                String::new()
            };
            format!(
                "Daily {label} IC{}{smoothing}",
                if share { " share" } else { "" }
            )
        } else {
            format!("Cumulative {label} IC{}", if share { " share" } else { "" })
        };
        let paint = PlotPaint {
            prepared: self.prepared.clone(),
            plot,
            hidden: self.hidden.clone(),
            hovered_series: self.hovered_series,
            range: self.range(),
            y_max: f64::from(self.y_max[plot].tick(window)),
            reveal: self.reveal.tick(window),
            hover_x: self.hover.map(|h| h.x),
            geometry: self.geometry.clone(),
        };
        let tooltip = self
            .hover
            .filter(|h| h.plot == plot && self.drag.is_none())
            .and_then(|h| self.tooltip(h));

        widgets::card()
            .flex_1()
            .min_h(px(150.))
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .pt_2()
                    .child(
                        div()
                            .font_family(theme::DISPLAY)
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_muted())
                            .child(title),
                    )
                    .when(plot == 0 && self.x_range.is_none(), |this| {
                        this.child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme::text_faint())
                                .child("Scroll to zoom · drag to pan · double-click to reset"),
                        )
                    }),
            )
            .child(
                div()
                    .id(ElementId::from(("plot", plot)))
                    .relative()
                    .flex_1()
                    .cursor(if self.drag.is_some() {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::Crosshair
                    })
                    .child(paint.into_canvas())
                    .children(tooltip)
                    .on_mouse_move(cx.listener(move |this, e, _, cx| this.mouse_move(plot, e, cx)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e, _, cx| this.mouse_down(plot, e, cx)),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.drag = None;
                            cx.notify();
                        }),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.drag = None;
                            cx.notify();
                        }),
                    )
                    .on_scroll_wheel(cx.listener(move |this, e, _, cx| this.scroll(plot, e, cx)))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered {
                            this.hover = None;
                            cx.notify();
                        }
                    })),
            )
    }

    /// Values of every visible series at the hovered date, largest first.
    fn tooltip(&self, hover: Hover) -> Option<gpui::AnyElement> {
        let geometry = self.geometry.borrow();
        let canvas = geometry.canvas[hover.plot]?;
        let prepared = &self.prepared;
        let index = prepared.nearest(hover.x)?;
        let mut rows: Vec<(usize, f64)> = prepared
            .series
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.hidden.get(*i).copied().unwrap_or(false))
            .map(|(i, s)| (i, s.values[hover.plot][index]))
            .collect();
        if rows.is_empty() {
            return None;
        }
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        let more = rows.len().saturating_sub(TOOLTIP_ROWS);
        rows.truncate(TOOLTIP_ROWS);
        let unit = if prepared.share { "%" } else { "" };

        const WIDTH: f32 = 250.;
        let local_x = f32::from(hover.position.x - canvas.left());
        let local_y = f32::from(hover.position.y - canvas.top());
        let left = if local_x + 18. + WIDTH > f32::from(canvas.size.width) {
            local_x - 18. - WIDTH
        } else {
            local_x + 18.
        };
        let height = 34. + 20. * rows.len() as f32 + if more > 0 { 18. } else { 0. };
        let top = (local_y - height / 2.)
            .min(f32::from(canvas.size.height) - height - 4.)
            .max(4.);

        Some(
            div()
                .absolute()
                .left(px(left.max(4.)))
                .top(px(top))
                .w(px(WIDTH))
                .p_2()
                .rounded_lg()
                .bg(theme::overlay().opacity(0.96))
                .border_1()
                .border_color(theme::line_strong())
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .pb_1()
                        .font_family(theme::DISPLAY)
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::accent_text())
                        .child(prepared.format_x(prepared.xs[index])),
                )
                .children(rows.into_iter().map(|(i, value)| {
                    let s = &prepared.series[i];
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .h(px(18.))
                        .child(div().size(px(8.)).rounded_full().bg(theme::series(s.color)))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(theme::text())
                                .child(s.name.clone()),
                        )
                        .child(
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(12.))
                                .text_color(theme::text_muted())
                                .child(format!("{}{unit}", axis::format_value(value))),
                        )
                }))
                .when(more > 0, |this| {
                    this.child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme::text_faint())
                            .child(format!("and {more} more")),
                    )
                })
                .with_animation(
                    ElementId::from(("tooltip-in", hover.plot)),
                    Animation::new(anim::FAST),
                    |this, t| this.opacity(t),
                )
                .into_any_element(),
        )
    }
}

impl Render for ChartView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refresh();
        // Glide the y axes to the range of what is visible.
        let range = self.range();
        for plot in 0..2 {
            let target = if self.prepared.share {
                100.0
            } else {
                let max = self.prepared.max_in(plot, range, &self.hidden);
                if max > 0.0 { max * 1.08 } else { 1.0 }
            } as f32;
            if self.y_ready {
                self.y_max[plot].set(target, anim::MEDIUM);
            } else {
                self.y_max[plot].snap(target);
            }
        }
        self.y_ready = true;

        let geometry = self.geometry.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(self.toolbar(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(self.legend(cx))
                    .child(self.plot(0, window, cx))
                    .child(self.plot(1, window, cx))
                    .child(
                        canvas(
                            move |bounds, _, _| geometry.borrow_mut().area = Some(bounds),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    ),
            )
    }
}

impl Drop for ChartView {
    fn drop(&mut self) {
        for path in &self.temp_files {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn metrics_of(graph: &GraphData) -> Vec<Metric> {
    match graph.metrics() {
        metrics if metrics.is_empty() => vec![Metric::Mil],
        metrics => metrics,
    }
}

// ----- painting -----------------------------------------------------------------

/// Everything one plot needs to paint itself.
struct PlotPaint {
    prepared: Rc<Prepared>,
    plot: usize,
    hidden: Vec<bool>,
    hovered_series: Option<usize>,
    range: (f64, f64),
    y_max: f64,
    reveal: f32,
    hover_x: Option<f64>,
    geometry: Rc<RefCell<Geometry>>,
}

impl PlotPaint {
    fn into_canvas(self) -> impl IntoElement {
        let geometry = self.geometry.clone();
        let plot = self.plot;
        canvas(
            move |bounds, _, _| {
                let inner = Bounds::new(
                    point(
                        bounds.left() + px(MARGIN_LEFT),
                        bounds.top() + px(MARGIN_TOP),
                    ),
                    size(
                        (bounds.size.width - px(MARGIN_LEFT + MARGIN_RIGHT)).max(px(10.)),
                        (bounds.size.height - px(MARGIN_TOP + MARGIN_BOTTOM)).max(px(10.)),
                    ),
                );
                let mut g = geometry.borrow_mut();
                g.canvas[plot] = Some(bounds);
                g.plot[plot] = Some(inner);
                inner
            },
            move |_, inner, window, cx| self.paint(inner, window, cx),
        )
        .size_full()
    }

    fn paint(&self, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let (x0, x1) = self.range;
        let y_max = self.y_max.max(f64::MIN_POSITIVE);
        let width = f32::from(area.size.width);
        let height = f32::from(area.size.height);
        let to_px = |x: f64, y: f64| -> Point<Pixels> {
            let tx = ((x - x0) / (x1 - x0)) as f32;
            let ty = (y / y_max) as f32;
            point(
                area.left() + px(tx * width),
                area.bottom() - px(ty.clamp(-0.05, 1.05) * height),
            )
        };

        // Horizontal grid and y labels.
        let y_ticks = axis::nice_ticks(0.0, y_max, ((height / 46.) as usize).max(2));
        for &value in &y_ticks {
            let y = to_px(x0, value).y;
            window.paint_quad(fill(
                Bounds::new(point(area.left(), y), size(area.size.width, px(1.))),
                theme::line().opacity(if value == 0.0 { 1.0 } else { 0.6 }),
            ));
            let text = if self.prepared.share {
                format!("{value:.0}%")
            } else {
                axis::format_si(value)
            };
            paint_text(
                window,
                cx,
                text,
                point(area.left() - px(8.), y - px(7.)),
                Align::Right,
                theme::text_faint(),
            );
        }

        // Vertical grid and x labels.
        let max_labels = ((width / 95.) as usize).max(2);
        let (x_ticks, step) = if self.prepared.relative {
            (axis::nice_ticks(x0, x1, max_labels), 0.0)
        } else {
            axis::date_ticks(x0, x1, max_labels)
        };
        for &value in &x_ticks {
            let x = to_px(value, 0.0).x;
            if x < area.left() - px(1.) || x > area.right() + px(1.) {
                continue;
            }
            window.paint_quad(fill(
                Bounds::new(point(x, area.top()), size(px(1.), area.size.height)),
                theme::line().opacity(0.35),
            ));
            let text = if self.prepared.relative {
                format!("Day {value:.0}")
            } else {
                axis::format_date_tick(value, step)
            };
            paint_text(
                window,
                cx,
                text,
                point(x, area.bottom() + px(6.)),
                Align::Center,
                theme::text_faint(),
            );
        }

        // Lines, revealed from the left during the draw-in.
        let span = self.prepared.visible(self.range);
        let reveal = self.reveal.clamp(0.0, 1.0);
        let clip = Bounds::new(
            point(area.left() - px(4.), area.top() - px(4.)),
            size(px(width * reveal + 8.), area.size.height + px(8.)),
        );
        let dimmed = self.hovered_series.is_some();
        let buckets = (width as usize).max(1);
        window.with_content_mask(Some(ContentMask { bounds: clip }), |window| {
            for (i, series) in self.prepared.series.iter().enumerate() {
                if self.hidden.get(i).copied().unwrap_or(false) {
                    continue;
                }
                let values = &series.values[self.plot][span.clone()];
                let xs = &self.prepared.xs[span.clone()];
                let points = decimate(xs, values, buckets);
                if points.len() < 2 {
                    continue;
                }
                let hovered = self.hovered_series == Some(i);
                let mut builder = PathBuilder::stroke(px(if hovered { 2.6 } else { 1.6 }));
                let mut iter = points.iter().map(|&(x, y)| to_px(x, y));
                if let Some(first) = iter.next() {
                    builder.move_to(first);
                }
                for p in iter {
                    builder.line_to(p);
                }
                let color = theme::series(series.color);
                let color = if dimmed && !hovered {
                    color.opacity(0.25)
                } else {
                    color
                };
                if let Ok(path) = builder.build() {
                    window.paint_path(path, color);
                }
            }
        });

        // Leading dots riding the draw-in edge.
        if reveal < 1.0 {
            let x = x0 + (x1 - x0) * f64::from(reveal);
            if let Some(index) = self.prepared.nearest(x) {
                for (i, series) in self.prepared.series.iter().enumerate() {
                    if self.hidden.get(i).copied().unwrap_or(false) {
                        continue;
                    }
                    let y = series.values[self.plot][index];
                    let p = point(area.left() + px(width * reveal), to_px(x, y).y);
                    let color = theme::series(series.color);
                    dot(window, p, 7., color.opacity(0.25));
                    dot(window, p, 3.5, color);
                }
            }
        }

        // Crosshair and the hovered values.
        if let Some(x) = self.hover_x
            && let Some(index) = self.prepared.nearest(x)
        {
            let x = self.prepared.xs[index];
            let px_x = to_px(x, 0.0).x;
            if px_x >= area.left() && px_x <= area.right() {
                let mut builder = PathBuilder::stroke(px(1.)).dash_array(&[px(4.), px(4.)]);
                builder.move_to(point(px_x, area.top()));
                builder.line_to(point(px_x, area.bottom()));
                if let Ok(path) = builder.build() {
                    window.paint_path(path, theme::accent().opacity(0.6));
                }
                for (i, series) in self.prepared.series.iter().enumerate() {
                    if self.hidden.get(i).copied().unwrap_or(false) {
                        continue;
                    }
                    let p = to_px(x, series.values[self.plot][index]);
                    dot(window, p, 4.5, theme::surface());
                    dot(window, p, 3., theme::series(series.color));
                }
            }
        }
    }
}

/// Keeps at most two points (min and max) per horizontal pixel bucket, so a
/// long game draws as fast as a short one without losing peaks.
fn decimate(xs: &[f64], ys: &[f64], buckets: usize) -> Vec<(f64, f64)> {
    let n = xs.len().min(ys.len());
    if n <= buckets * 2 {
        return xs.iter().copied().zip(ys.iter().copied()).take(n).collect();
    }
    let per = n.div_ceil(buckets);
    let mut out = Vec::with_capacity(buckets * 2 + 2);
    for start in (0..n).step_by(per) {
        let end = (start + per).min(n);
        let (mut lo, mut hi) = (start, start);
        for i in start..end {
            if ys[i] < ys[lo] {
                lo = i;
            }
            if ys[i] > ys[hi] {
                hi = i;
            }
        }
        let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        out.push((xs[a], ys[a]));
        if b != a {
            out.push((xs[b], ys[b]));
        }
    }
    if let Some(&last) = out.last()
        && last.0 != xs[n - 1]
    {
        out.push((xs[n - 1], ys[n - 1]));
    }
    out
}

fn dot(window: &mut Window, center: Point<Pixels>, radius: f32, color: Hsla) {
    let r = px(radius);
    window.paint_quad(quad(
        Bounds::new(point(center.x - r, center.y - r), size(r * 2., r * 2.)),
        r,
        color,
        px(0.),
        gpui::transparent_black(),
        gpui::BorderStyle::Solid,
    ));
}

enum Align {
    Right,
    Center,
}

fn paint_text(
    window: &mut Window,
    cx: &mut App,
    text: String,
    origin: Point<Pixels>,
    align: Align,
    color: Hsla,
) {
    let font_size = px(11.);
    let run = TextRun {
        len: text.len(),
        font: gpui::font(theme::MONO),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.into(), font_size, &[run], None);
    let x = match align {
        Align::Right => origin.x - line.width,
        Align::Center => origin.x - line.width / 2.,
    };
    let _ = line.paint(point(x, origin.y), px(14.), window, cx);
}

#[cfg(test)]
mod tests {
    use super::decimate;

    #[test]
    fn decimation_keeps_extremes() {
        let xs: Vec<f64> = (0..1000).map(f64::from).collect();
        let mut ys = vec![1.0; 1000];
        ys[500] = 99.0;
        ys[700] = -5.0;
        let out = decimate(&xs, &ys, 50);
        assert!(out.len() <= 102);
        assert!(out.iter().any(|p| p.1 == 99.0));
        assert!(out.iter().any(|p| p.1 == -5.0));
        assert_eq!(out.last().unwrap().0, 999.0);
        assert_eq!(decimate(&xs[..10], &ys[..10], 50).len(), 10);
    }
}
