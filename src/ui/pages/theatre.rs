//! Theatre: data files, nation selection and graph generation.

use gpui::{
    Animation, AnimationExt, Context, ElementId, Entity, FontWeight, Hsla, SharedString,
    Subscription, Window, div, prelude::*, px,
};

use crate::{
    data::Tag,
    ui::{
        anim,
        icons::Icon,
        state::{AppState, GraphRequest, LoadState},
        text_input::{InputEvent, TextInput},
        theme,
        widgets::{self, button, icon_button},
    },
};

pub struct TheatrePage {
    state: Entity<AppState>,
    filter: Entity<TextInput>,
    _subscriptions: Vec<Subscription>,
}

impl TheatrePage {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| TextInput::new("Filter nations…", window, cx));
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
                if *event == InputEvent::Changed {
                    cx.notify();
                }
            }),
        ];
        Self {
            state,
            filter,
            _subscriptions: subscriptions,
        }
    }

    fn file_card(&self, slot: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let file = &state.files[slot];
        let accent = if slot == 0 {
            theme::accent_text()
        } else {
            theme::compare()
        };
        let role = if slot == 0 { "Primary" } else { "Comparison" };
        let title = file.title();
        let loaded = title.is_some();

        let detail: gpui::AnyElement = match &file.state {
            LoadState::Empty => div()
                .text_size(px(12.))
                .text_color(theme::text_faint())
                .child(if slot == 0 {
                    "Load the latest game output, browse for a file, or drop one anywhere on \
                     the window."
                } else {
                    "Optional: a second game to compare against."
                })
                .into_any_element(),
            LoadState::Loading => div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child("Parsing…"),
                )
                .child(widgets::sweep_bar(
                    ElementId::from(("load-sweep", slot)),
                    accent,
                ))
                .into_any_element(),
            LoadState::Ready { data, .. } => {
                let dates = data.dates();
                let period = match (dates.first(), dates.last()) {
                    (Some(a), Some(b)) => format!("{a}  →  {b}"),
                    _ => "no dates".to_owned(),
                };
                let stats = data.stats();
                div()
                    .id(ElementId::from(("file-stats", slot)))
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(widgets::badge(format!("{} dates", dates.len()), accent))
                    .child(widgets::badge(
                        format!("{} nations", data.tags().len()),
                        theme::text_muted(),
                    ))
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child(period),
                    )
                    .when(file.saving, |this| {
                        this.child(widgets::badge("saving to library", theme::success()))
                    })
                    .tooltip(widgets::Tooltip::text(format!(
                        "{} lines read, {} valid, {} errors",
                        stats.lines,
                        stats.valid,
                        stats.errors()
                    )))
                    .with_animation(
                        ElementId::from(("file-ready", slot * 1_000_000 + dates.len())),
                        Animation::new(anim::MEDIUM).with_easing(anim::ease_out_cubic),
                        |this, t| this.opacity(t),
                    )
                    .into_any_element()
            }
            LoadState::Failed(err) => div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(12.))
                .text_color(theme::danger())
                .child(Icon::Alert.el(px(14.), theme::danger()))
                .child(div().truncate().child(format!("Could not load: {err}")))
                .into_any_element(),
        };

        let state_handle = self.state.clone();
        let state_clear = self.state.clone();
        let state_latest = self.state.clone();
        widgets::card()
            .flex_1()
            .min_w(px(0.))
            .relative()
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(2.))
                    .bg(if loaded { accent } else { theme::line() }),
            )
            .child(
                div()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(widgets::label(format!("Data file {} · {role}", slot + 1)))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .when(loaded, |this| {
                                        this.child(
                                            icon_button(ElementId::from(("clear", slot)), Icon::X)
                                                .compact()
                                                .tooltip("Unload this file")
                                                .on_click(move |_, _, cx| {
                                                    state_clear
                                                        .update(cx, |s, cx| s.clear_slot(slot, cx))
                                                }),
                                        )
                                    })
                                    .when(slot == 0, |this| {
                                        this.child(
                                            button("load-latest", "Latest")
                                                .icon(Icon::Crosshair)
                                                .compact()
                                                .tooltip(
                                                    "Load the newest file DataCollection wrote \
                                                     in the HOI4 folder",
                                                )
                                                .on_click(move |_, _, cx| {
                                                    state_latest.update(cx, |s, cx| {
                                                        s.load_latest_output(cx)
                                                    })
                                                }),
                                        )
                                    })
                                    .child(
                                        button(ElementId::from(("browse", slot)), "Browse")
                                            .icon(Icon::Folder)
                                            .compact()
                                            .on_click(move |_, _, cx| {
                                                state_handle
                                                    .update(cx, |s, cx| s.browse_file(slot, cx))
                                            }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .size(px(36.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_md()
                                    .bg(if loaded {
                                        accent.opacity(0.14)
                                    } else {
                                        theme::raised()
                                    })
                                    .child(Icon::File.el(
                                        px(18.),
                                        if loaded { accent } else { theme::text_faint() },
                                    )),
                            )
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .truncate()
                                    .font_family(theme::DISPLAY)
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if loaded {
                                        theme::text()
                                    } else {
                                        theme::text_faint()
                                    })
                                    .child(title.unwrap_or_else(|| "No file loaded".to_owned())),
                            ),
                    )
                    .child(detail),
            )
    }

    fn nations(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.filter.read(cx).text().to_lowercase();
        let state = self.state.read(cx);
        let columns = state.countries.columns().to_vec();
        let selected_count = state.selected_tags().len();

        // Gather everything from the state first; building elements needs `cx`.
        type Column = (
            usize,
            String,
            Hsla,
            usize,
            usize,
            Vec<(Tag, Option<String>, bool)>,
        );
        let column_data: Vec<Column> = columns
            .iter()
            .enumerate()
            .map(|(index, (name, tags))| {
                let color = theme::group_color(index, name);
                let picked = tags.iter().filter(|t| state.selected.contains(t)).count();
                let visible = tags
                    .iter()
                    .map(|&tag| {
                        (
                            tag,
                            state.country_name(tag).map(str::to_owned),
                            state.selected.contains(&tag),
                        )
                    })
                    .filter(|(tag, name, _)| {
                        query.is_empty()
                            || tag.to_string().to_lowercase().contains(&query)
                            || name
                                .as_deref()
                                .is_some_and(|n| n.to_lowercase().contains(&query))
                    })
                    .collect();
                (index, name.clone(), color, picked, tags.len(), visible)
            })
            .collect();
        let body: gpui::AnyElement = if column_data.is_empty() {
            empty_nations().into_any_element()
        } else {
            let elements: Vec<gpui::AnyElement> = column_data
                .into_iter()
                .map(|(index, name, color, picked, total, visible)| {
                    self.column(index, &name, color, picked, total, visible)
                        .into_any_element()
                })
                .collect();
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .gap_3()
                .children(elements)
                .into_any_element()
        };

        let state_clear = self.state.clone();
        widgets::card()
            .flex_1()
            .min_h(px(0.))
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(widgets::label("Nations"))
                    .child(widgets::badge(
                        format!("{selected_count} selected"),
                        if selected_count > 0 {
                            theme::accent_text()
                        } else {
                            theme::text_faint()
                        },
                    ))
                    .child(div().flex_1())
                    .child(
                        div()
                            .w(px(240.))
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(Icon::Search.el(px(14.), theme::text_faint()))
                            .child(self.filter.clone()),
                    )
                    .child(
                        button("clear-selection", "Clear")
                            .compact()
                            .ghost()
                            .disabled(selected_count == 0)
                            .on_click(move |_, _, cx| {
                                state_clear.update(cx, |s, cx| s.clear_selection(cx))
                            }),
                    ),
            )
            .child(body)
    }

    #[allow(clippy::too_many_arguments)]
    fn column(
        &self,
        index: usize,
        name: &str,
        color: Hsla,
        picked: usize,
        total: usize,
        visible: Vec<(Tag, Option<String>, bool)>,
    ) -> impl IntoElement {
        let state_toggle = self.state.clone();
        let chips = visible.into_iter().map(|(tag, name, selected)| {
            let state = self.state.clone();
            let id = SharedString::from(format!("chip-{tag}"));
            div()
                .id(ElementId::from((id.clone(), usize::from(selected))))
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(26.))
                .px(px(8.))
                .rounded_md()
                .border_1()
                .cursor_pointer()
                .border_color(if selected {
                    color.opacity(0.7)
                } else {
                    theme::line()
                })
                .bg(if selected {
                    color.opacity(0.18)
                } else {
                    theme::raised()
                })
                .hover(|s| s.border_color(theme::line_strong()))
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if selected { color } else { theme::text_faint() })
                        .child(tag.to_string()),
                )
                .when_some(name, |this, name| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .whitespace_nowrap()
                            .text_color(if selected {
                                theme::text()
                            } else {
                                theme::text_muted()
                            })
                            .child(name),
                    )
                })
                .on_click(move |_, _, cx| state.update(cx, |s, cx| s.toggle_tag(tag, cx)))
                // A brief glow whenever the chip is ticked.
                .with_animation(
                    ElementId::from((id, 10 + usize::from(selected))),
                    Animation::new(anim::MEDIUM).with_easing(anim::ease_out_cubic),
                    move |this, t| {
                        if selected {
                            this.bg(color.opacity(0.45 - 0.27 * t))
                        } else {
                            this
                        }
                    },
                )
        });

        let all = picked == total && total > 0;
        div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .rounded_md()
            .bg(theme::ink())
            .border_1()
            .border_color(theme::line())
            .overflow_hidden()
            .child(div().h(px(2.)).bg(color.opacity(0.8)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme::line())
                    .child(widgets::dot(color))
                    .child(
                        div()
                            .font_family(theme::DISPLAY)
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text())
                            .child(name.to_owned()),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(px(11.))
                            .text_color(theme::text_faint())
                            .child(format!("{picked}/{total}")),
                    )
                    .child(div().flex_1())
                    .child(
                        button(
                            ElementId::from(("toggle-col", index)),
                            if all { "None" } else { "All" },
                        )
                        .compact()
                        .ghost()
                        .disabled(total == 0)
                        .on_click(move |_, _, cx| {
                            state_toggle.update(cx, |s, cx| s.toggle_column(index, cx))
                        }),
                    ),
            )
            .child(
                div()
                    .id(ElementId::from(("col-scroll", index)))
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .p_2()
                    .child(div().flex().flex_wrap().gap(px(6.)).children(chips)),
            )
    }

    fn generate_dock(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let groups = if state.settings.use_custom_groups {
            "Groups"
        } else {
            "Factions"
        };
        let make =
            |id: &'static str, label: String, icon: Icon, request: GraphRequest, primary: bool| {
                let blocker = state.blocker(request);
                let handle = self.state.clone();
                let mut b = button(id, label)
                    .icon(icon)
                    .large()
                    .full_width()
                    .disabled(blocker.is_some())
                    .on_click(move |_, _, cx| handle.update(cx, |s, cx| s.generate(request, cx)));
                if primary {
                    b = b.primary();
                }
                if let Some(reason) = blocker {
                    b = b.tooltip(reason);
                }
                b
            };
        let group_box = |title: &'static str, a: widgets::Button, b: widgets::Button| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap_2()
                .child(widgets::label(title))
                .child(div().flex().gap_2().child(a).child(b))
        };
        widgets::card()
            .p_4()
            .flex_row()
            .gap_6()
            .child(group_box(
                "Graph data file 1",
                make(
                    "gen-individual",
                    "Nations".to_owned(),
                    Icon::User,
                    GraphRequest::Individual,
                    true,
                ),
                make(
                    "gen-factions",
                    groups.to_owned(),
                    Icon::Users,
                    GraphRequest::Factions,
                    false,
                ),
            ))
            .child(div().w(px(1.)).bg(theme::line()))
            .child(group_box(
                "Compare file 1 with file 2",
                make(
                    "gen-compare-individual",
                    "Nations".to_owned(),
                    Icon::Compare,
                    GraphRequest::CompareIndividual,
                    false,
                ),
                make(
                    "gen-compare-factions",
                    groups.to_owned(),
                    Icon::Compare,
                    GraphRequest::CompareFactions,
                    false,
                ),
            ))
    }
}

fn empty_nations() -> impl IntoElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .rounded_md()
        .border_1()
        .border_color(theme::line())
        .bg(theme::ink())
        .child(Icon::Map.el(px(40.), theme::line_strong()))
        .child(
            div()
                .font_family(theme::DISPLAY)
                .text_size(px(17.))
                .text_color(theme::text_muted())
                .child("No nations yet"),
        )
        .child(
            div()
                .max_w(px(420.))
                .text_center()
                .text_size(px(13.))
                .text_color(theme::text_faint())
                .child(
                    "Load a data file (or drop it onto the window), or tick games in the \
                     Library, and their nations appear here grouped by faction.",
                ),
        )
}

impl Render for TheatrePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .child(widgets::page_title(
                "Theatre",
                "Load game data, choose nations, generate graphs.",
            ))
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(self.file_card(0, cx))
                    .child(self.file_card(1, cx)),
            )
            .child(self.nations(cx))
            .child(self.generate_dock(cx))
    }
}
