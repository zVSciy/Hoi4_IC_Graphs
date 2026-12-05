//! Small reusable components, all styled from [`super::theme`].

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt, App, ClickEvent, Context, Div, ElementId, EventEmitter, FontWeight,
    Hsla, IntoElement, ParentElement, Pixels, RenderOnce, SharedString, Stateful, Styled, Window,
    anchored, deferred, div, prelude::*, px,
};

use super::{
    anim,
    icons::{Icon, icon},
    theme,
};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

// ----- surfaces ---------------------------------------------------------------

/// A raised panel with a hairline border.
pub fn card() -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme::surface())
        .border_1()
        .border_color(theme::line())
        .rounded_lg()
}

/// Small uppercase caption above a group of controls.
pub fn label(text: impl Into<SharedString>) -> Div {
    div()
        .font_family(theme::DISPLAY)
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::text_faint())
        .child(text.into().to_uppercase())
}

/// Page heading with an optional subtitle.
pub fn page_title(title: &'static str, subtitle: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .font_family(theme::DISPLAY)
                .text_size(px(26.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::text())
                .child(title),
        )
        .child(
            div()
                .text_size(px(13.))
                .text_color(theme::text_muted())
                .child(subtitle.into()),
        )
}

/// Rounded count or status lozenge.
pub fn badge(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .flex_none()
        .px(px(7.))
        .h(px(18.))
        .flex()
        .items_center()
        .rounded_full()
        .bg(color.opacity(0.16))
        .text_color(color)
        .font_family(theme::DISPLAY)
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

/// A softly pulsing dot (live / running indicators).
pub fn pulse_dot(id: impl Into<ElementId>, color: Hsla) -> impl IntoElement {
    div()
        .flex_none()
        .size(px(8.))
        .rounded_full()
        .bg(color)
        .with_animation(
            id,
            Animation::new(Duration::from_millis(1400))
                .repeat()
                .with_easing(gpui::pulsating_between(0.35, 1.0)),
            |this, t| this.opacity(t),
        )
}

/// A static status dot.
pub fn dot(color: Hsla) -> Div {
    div().flex_none().size(px(8.)).rounded_full().bg(color)
}

/// Indeterminate progress: a short bar sweeping across a track.
pub fn sweep_bar(id: impl Into<ElementId>, color: Hsla) -> impl IntoElement {
    div()
        .relative()
        .w_full()
        .h(px(3.))
        .rounded_full()
        .overflow_hidden()
        .bg(color.opacity(0.15))
        .child(
            div()
                .absolute()
                .top_0()
                .h_full()
                .w(gpui::relative(0.35))
                .rounded_full()
                .bg(color)
                .with_animation(
                    id,
                    Animation::new(Duration::from_millis(1100))
                        .repeat()
                        .with_easing(gpui::ease_in_out),
                    |this, t| this.left(gpui::relative(-0.35 + 1.35 * t)),
                ),
        )
}

/// Fades and lifts content in when it first appears (keyed by `id`).
pub fn rise_in(id: impl Into<ElementId>, child: impl IntoElement) -> impl IntoElement {
    div().relative().size_full().child(child).with_animation(
        id,
        Animation::new(anim::MEDIUM).with_easing(anim::ease_out_cubic),
        |this, t| this.opacity(t).top(px(10. * (1. - t))),
    )
}

// ----- tooltip ----------------------------------------------------------------

pub struct Tooltip(SharedString);

impl Tooltip {
    pub fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
        let text = text.into();
        move |_, cx| cx.new(|_| Tooltip(text.clone())).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .pl(px(10.))
            .pt(px(8.))
            .child(
                div()
                    .max_w(px(320.))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(theme::overlay())
                    .border_1()
                    .border_color(theme::line_strong())
                    .shadow_lg()
                    .text_size(px(12.))
                    .text_color(theme::text())
                    .font_family(theme::BODY)
                    .child(self.0.clone()),
            )
            .with_animation(
                "tooltip",
                Animation::new(anim::FAST).with_easing(anim::ease_out_cubic),
                |this, t| this.opacity(t),
            )
    }
}

// ----- button -----------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// Accent fill: the main action of an area.
    Primary,
    /// Outlined.
    Secondary,
    /// Text only, highlighted on hover.
    Ghost,
    Danger,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<Icon>,
    variant: Variant,
    compact: bool,
    large: bool,
    full_width: bool,
    disabled: bool,
    selected: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button {
        id: id.into(),
        label: Some(label.into()),
        icon: None,
        variant: Variant::Secondary,
        compact: false,
        large: false,
        full_width: false,
        disabled: false,
        selected: false,
        tooltip: None,
        on_click: None,
    }
}

pub fn icon_button(id: impl Into<ElementId>, icon: Icon) -> Button {
    Button {
        label: None,
        icon: Some(icon),
        variant: Variant::Ghost,
        ..button(id, "")
    }
}

impl Button {
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }
    pub fn primary(self) -> Self {
        self.variant(Variant::Primary)
    }
    pub fn ghost(self) -> Self {
        self.variant(Variant::Ghost)
    }
    pub fn danger(self) -> Self {
        self.variant(Variant::Danger)
    }
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    pub fn large(mut self) -> Self {
        self.large = true;
        self
    }
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }
    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (bg, fg, border, hover_bg, hover_fg) = match self.variant {
            Variant::Primary => (
                theme::accent(),
                theme::on_accent(),
                theme::accent(),
                theme::accent_hover(),
                theme::on_accent(),
            ),
            Variant::Secondary => (
                theme::raised(),
                theme::text(),
                theme::line_strong(),
                theme::hover(),
                theme::text(),
            ),
            Variant::Ghost => (
                gpui::transparent_black(),
                theme::text_muted(),
                gpui::transparent_black(),
                theme::hover(),
                theme::text(),
            ),
            Variant::Danger => (
                theme::danger().opacity(0.14),
                theme::danger(),
                theme::danger().opacity(0.4),
                theme::danger().opacity(0.24),
                theme::danger(),
            ),
        };
        let (bg, fg, border) = if self.selected {
            (
                theme::accent().opacity(0.16),
                theme::accent_text(),
                theme::accent().opacity(0.5),
            )
        } else {
            (bg, fg, border)
        };
        let height = if self.compact {
            px(26.)
        } else if self.large {
            px(40.)
        } else {
            px(32.)
        };
        let icon_only = self.label.is_none();
        let disabled = self.disabled;
        let mut el = div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(px(7.))
            .h(height)
            .when(icon_only, |this| this.w(height))
            .when(!icon_only, |this| {
                this.px(if self.compact { px(10.) } else { px(14.) })
            })
            .when(self.full_width, |this| this.w_full().flex_shrink())
            .rounded_md()
            .border_1()
            .border_color(border)
            .bg(bg)
            .text_color(fg)
            .font_family(theme::BODY)
            .text_size(if self.compact { px(12.) } else { px(13.) })
            .font_weight(if self.variant == Variant::Primary {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .when_some(self.icon, |this, i| {
                this.child(i.el(px(if self.compact { 14. } else { 16. }), fg))
            })
            .when_some(self.label, |this, label| {
                this.child(div().whitespace_nowrap().child(label))
            });
        if disabled {
            el = el.opacity(0.4).cursor_not_allowed();
        } else {
            el = el
                .cursor_pointer()
                .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
                .active(|s| s.opacity(0.8));
            if let Some(handler) = self.on_click {
                el = el.on_click(move |e, w, cx| handler(e, w, cx));
            }
        }
        if let Some(text) = self.tooltip {
            el = el.tooltip(Tooltip::text(text));
        }
        el
    }
}

// ----- toggle switch ----------------------------------------------------------

/// Pill switch whose knob glides across when flipped.
pub fn switch(
    id: impl Into<SharedString>,
    on: bool,
    disabled: bool,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let (track, knob) = if on {
        (theme::accent(), theme::on_accent())
    } else {
        (theme::line_strong(), theme::text_muted())
    };
    // Keyed on the state, so the slide replays whenever it flips.
    let knob = div()
        .absolute()
        .top(px(3.))
        .size(px(14.))
        .rounded_full()
        .bg(knob)
        .shadow_sm()
        .with_animation(
            ElementId::from((id.clone(), usize::from(on))),
            Animation::new(anim::MEDIUM),
            move |this, t| {
                let t = anim::ease_out_back(t);
                let (from, to) = if on { (3., 19.) } else { (19., 3.) };
                this.left(px(from + (to - from) * t))
            },
        );
    let mut el = div()
        .id(ElementId::from((id, 99usize)))
        .relative()
        .flex_none()
        .w(px(36.))
        .h(px(20.))
        .rounded_full()
        .bg(track)
        .child(knob);
    if disabled {
        el = el.opacity(0.4).cursor_not_allowed();
    } else {
        el = el
            .cursor_pointer()
            .on_click(move |_, w, cx| on_toggle(!on, w, cx));
    }
    el
}

/// A switch with a label and optional hint, as one clickable row.
pub fn switch_row(
    id: &'static str,
    on: bool,
    disabled: bool,
    text: impl Into<SharedString>,
    hint: Option<&'static str>,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + Clone + 'static,
) -> impl IntoElement {
    let toggle = on_toggle.clone();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .py(px(6.))
        .when(disabled, |this| this.opacity(0.45))
        .when(!disabled, |this| {
            this.cursor_pointer()
                .on_click(move |_, w, cx| toggle(!on, w, cx))
        })
        .child(switch(format!("{id}-switch"), on, disabled, on_toggle))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(theme::text())
                        .child(text.into()),
                )
                .when_some(hint, |this, hint| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_faint())
                            .child(hint),
                    )
                }),
        )
}

// ----- checkbox ---------------------------------------------------------------

/// Square checkbox; the tick pops in when checked.
pub fn checkbox(id: impl Into<SharedString>, checked: bool, accent: Hsla) -> Div {
    let id: SharedString = id.into();
    div()
        .flex_none()
        .size(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(if checked {
            accent
        } else {
            theme::line_strong()
        })
        .bg(if checked { accent } else { theme::ink() })
        .when(checked, |this| {
            this.child(Icon::Check.el(px(12.), theme::ink()).with_animation(
                ElementId::from((id, 1usize)),
                Animation::new(anim::MEDIUM),
                |svg, t| svg.size(px(12. * anim::ease_out_back(t).max(0.01))),
            ))
        })
}

// ----- segmented control ------------------------------------------------------

/// A row of mutually exclusive options.
pub fn segmented(
    id: &'static str,
    options: &[SharedString],
    selected: usize,
    on_select: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let on_select = Rc::new(on_select);
    div()
        .flex()
        .flex_none()
        .p(px(2.))
        .gap(px(2.))
        .rounded_md()
        .bg(theme::ink())
        .border_1()
        .border_color(theme::line())
        .children(options.iter().enumerate().map(|(i, text)| {
            let active = i == selected;
            let on_select = on_select.clone();
            let mut item = div()
                .id(ElementId::from((id, i)))
                .relative()
                .px(px(10.))
                .h(px(24.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .whitespace_nowrap()
                .cursor_pointer()
                .child(text.clone());
            if active {
                item = item
                    .bg(theme::overlay())
                    .text_color(theme::accent_text())
                    .shadow_sm();
            } else {
                item = item
                    .text_color(theme::text_muted())
                    .hover(|s| s.text_color(theme::text()))
                    .on_click(move |_, w, cx| on_select(i, w, cx));
            }
            item.into_any_element()
        }))
}

// ----- stepper ----------------------------------------------------------------

/// `− value +` control for small whole numbers.
#[allow(clippy::too_many_arguments)]
pub fn stepper(
    id: &'static str,
    value: u32,
    min: u32,
    max: u32,
    step: u32,
    suffix: &'static str,
    disabled: bool,
    on_change: impl Fn(u32, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let on_change = Rc::new(on_change);
    let dec = on_change.clone();
    let side = |id: ElementId, glyph: &'static str, enabled: bool| {
        div()
            .id(id)
            .w(px(26.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(theme::text_muted())
            .text_size(px(15.))
            .child(glyph)
            .when(enabled, |this| {
                this.cursor_pointer()
                    .hover(|s| s.bg(theme::hover()).text_color(theme::text()))
            })
            .when(!enabled, |this| this.opacity(0.35))
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(28.))
        .rounded_md()
        .overflow_hidden()
        .border_1()
        .border_color(theme::line_strong())
        .bg(theme::ink())
        .when(disabled, |this| this.opacity(0.45))
        .child(
            side(ElementId::from((id, 0usize)), "−", !disabled && value > min).when(
                !disabled && value > min,
                |this| {
                    this.on_click(move |_, w, cx| dec(value.saturating_sub(step).max(min), w, cx))
                },
            ),
        )
        .child(
            div()
                .min_w(px(64.))
                .px_2()
                .flex()
                .justify_center()
                .font_family(theme::MONO)
                .text_size(px(13.))
                .text_color(theme::text())
                .child(format!("{value}{suffix}")),
        )
        .child(
            side(ElementId::from((id, 1usize)), "+", !disabled && value < max).when(
                !disabled && value < max,
                |this| {
                    this.on_click(move |_, w, cx| {
                        on_change(value.saturating_add(step).min(max), w, cx)
                    })
                },
            ),
        )
}

// ----- dropdown ---------------------------------------------------------------

pub struct DropdownSelected(pub usize);

/// A button that opens a list of options.
pub struct Dropdown {
    id: SharedString,
    options: Vec<SharedString>,
    selected: Option<usize>,
    placeholder: SharedString,
    width: Pixels,
    open: bool,
    /// When the menu was last dismissed by an outside click; a click on the
    /// trigger right after must not reopen it.
    dismissed: Option<Instant>,
}

impl EventEmitter<DropdownSelected> for Dropdown {}

impl Dropdown {
    pub fn new(id: impl Into<SharedString>, width: Pixels) -> Self {
        Self {
            id: id.into(),
            options: Vec::new(),
            selected: None,
            placeholder: "None".into(),
            width,
            open: false,
            dismissed: None,
        }
    }

    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Updates the options; only notifies when something changed.
    pub fn set(&mut self, options: Vec<SharedString>, selected: Option<usize>, cx: &mut App) {
        let _ = cx;
        if self.options != options || self.selected != selected {
            self.options = options;
            self.selected = selected;
        }
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        let just_dismissed = self
            .dismissed
            .is_some_and(|t| t.elapsed() < Duration::from_millis(150));
        self.open = !self.open && !just_dismissed && !self.options.is_empty();
        cx.notify();
    }
}

impl Render for Dropdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self
            .selected
            .and_then(|i| self.options.get(i))
            .cloned()
            .unwrap_or_else(|| self.placeholder.clone());
        let open = self.open;
        let trigger =
            div()
                .id(ElementId::from((self.id.clone(), 0usize)))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .w(self.width)
                .h(px(30.))
                .px(px(10.))
                .rounded_md()
                .border_1()
                .border_color(if open {
                    theme::accent()
                } else {
                    theme::line_strong()
                })
                .bg(theme::ink())
                .cursor_pointer()
                .hover(|s| s.border_color(theme::accent().opacity(0.6)))
                .text_size(px(13.))
                .text_color(theme::text())
                .child(div().truncate().child(current))
                .child(
                    Icon::ChevronDown
                        .el(px(14.), theme::text_muted())
                        .with_transformation(gpui::Transformation::rotate(gpui::percentage(
                            if open { 0.5 } else { 0.0 },
                        ))),
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle(cx)));

        let menu = open.then(|| {
            let items = self.options.iter().enumerate().map(|(i, text)| {
                let active = Some(i) == self.selected;
                div()
                    .id(ElementId::from((self.id.clone(), i + 1)))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px(px(10.))
                    .h(px(28.))
                    .rounded(px(5.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(if active {
                        theme::accent_text()
                    } else {
                        theme::text()
                    })
                    .hover(|s| s.bg(theme::hover()))
                    .child(div().truncate().child(text.clone()))
                    .when(active, |this| {
                        this.child(icon(Icon::Check, theme::accent_text()))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open = false;
                        this.selected = Some(i);
                        cx.emit(DropdownSelected(i));
                        cx.notify();
                    }))
            });
            div().absolute().top(px(34.)).left_0().child(
                deferred(
                    anchored().snap_to_window_with_margin(px(8.)).child(
                        div()
                            .id(ElementId::from((self.id.clone(), 10_000usize)))
                            .occlude()
                            .w(self.width.max(px(160.)))
                            .max_h(px(320.))
                            .overflow_y_scroll()
                            .p(px(4.))
                            .rounded_lg()
                            .bg(theme::overlay())
                            .border_1()
                            .border_color(theme::line_strong())
                            .shadow_lg()
                            .children(items)
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                this.open = false;
                                this.dismissed = Some(Instant::now());
                                cx.notify();
                            }))
                            .with_animation(
                                ElementId::from((self.id.clone(), 10_001usize)),
                                Animation::new(anim::FAST).with_easing(anim::ease_out_cubic),
                                |this, t| this.opacity(t).mt(px(-6. * (1. - t))),
                            ),
                    ),
                )
                .with_priority(1),
            )
        });
        div().relative().child(trigger).children(menu)
    }
}
