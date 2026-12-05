//! Library: browse, annotate and compare stored games.

use gpui::{
    Animation, AnimationExt, Context, ElementId, Entity, Focusable, FontWeight, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use rustc_hash::FxHashMap;

use crate::{
    library::{self, GameMeta},
    ui::{
        anim, axis,
        icons::Icon,
        state::AppState,
        text_input::{InputEvent, TextInput},
        theme,
        widgets::{self, Dropdown, DropdownSelected, button, icon_button},
    },
};

/// Editable fields of one game.
struct RowInputs {
    name: Entity<TextInput>,
    version: Entity<TextInput>,
    notes: Entity<TextInput>,
    _subscriptions: [Subscription; 3],
}

pub struct LibraryPage {
    state: Entity<AppState>,
    search: Entity<TextInput>,
    version_filter: Entity<Dropdown>,
    /// `None`: all versions, `Some("")`: games without a version.
    filter_version: Option<String>,
    rows: FxHashMap<i64, RowInputs>,
    confirm_delete: Option<i64>,
    from_start: bool,
    _subscriptions: Vec<Subscription>,
}

impl LibraryPage {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search name, notes, version, path…", window, cx));
        let version_filter = cx.new(|_| Dropdown::new("library-version", px(170.)));
        let subscriptions = vec![
            cx.observe(&state, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if *event == InputEvent::Changed {
                    cx.notify();
                }
            }),
            cx.subscribe(&version_filter, |this, _, DropdownSelected(i), cx| {
                let versions = this.state.read(cx).library_versions.clone();
                this.filter_version = match *i {
                    0 => None,
                    i if i <= versions.len() => Some(versions[i - 1].clone()),
                    _ => Some(String::new()),
                };
                cx.notify();
            }),
        ];
        Self {
            state,
            search,
            version_filter,
            filter_version: None,
            rows: FxHashMap::default(),
            confirm_delete: None,
            from_start: false,
            _subscriptions: subscriptions,
        }
    }

    /// Creates inputs for new games and refreshes the text of games changed
    /// elsewhere (unless they are being edited).
    fn sync_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let games = self.state.read(cx).library_games.clone();
        self.rows.retain(|id, _| games.iter().any(|g| g.id == *id));
        for game in &games {
            match self.rows.get(&game.id) {
                Some(row) => {
                    for (input, text) in [
                        (&row.name, &game.name),
                        (&row.version, &game.version),
                        (&row.notes, &game.notes),
                    ] {
                        let focused = input.read(cx).focus_handle(cx).is_focused(window);
                        if !focused {
                            input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                        }
                    }
                }
                None => {
                    let make = |placeholder: &'static str,
                                text: &String,
                                mono: bool,
                                window: &mut Window,
                                cx: &mut Context<Self>| {
                        let text = text.clone();
                        cx.new(|cx| {
                            let mut input = TextInput::new(placeholder, window, cx);
                            if mono {
                                input = input.mono();
                            }
                            input.set_text(text, cx);
                            input
                        })
                    };
                    let name = make("name", &game.name, false, window, cx);
                    let version = make("1.15.4", &game.version, true, window, cx);
                    let notes = make("notes", &game.notes, false, window, cx);
                    let id = game.id;
                    let commit =
                        move |this: &mut Self, _, event: &InputEvent, cx: &mut Context<Self>| {
                            if *event == InputEvent::Committed {
                                this.commit(id, cx);
                            }
                        };
                    let subscriptions = [
                        cx.subscribe(&name, commit),
                        cx.subscribe(&version, commit),
                        cx.subscribe(&notes, commit),
                    ];
                    self.rows.insert(
                        id,
                        RowInputs {
                            name,
                            version,
                            notes,
                            _subscriptions: subscriptions,
                        },
                    );
                }
            }
        }
    }

    fn commit(&mut self, id: i64, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(&id) else {
            return;
        };
        let (name, version, notes) = (
            row.name.read(cx).text(),
            row.version.read(cx).text(),
            row.notes.read(cx).text(),
        );
        self.state.update(cx, |s, cx| {
            s.update_game_details(id, &name, &version, &notes, cx)
        });
    }

    fn visible<'a>(&self, games: &'a [GameMeta], query: &str) -> Vec<&'a GameMeta> {
        games
            .iter()
            .filter(|g| {
                g.matches(query) && self.filter_version.as_ref().is_none_or(|v| &g.version == v)
            })
            .collect()
    }

    fn toolbar(&self, shown: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let total = state.library_games.len();
        let selected = state.library_selection.len();
        let folder = state
            .library
            .as_ref()
            .and_then(|l| l.path().parent().map(|p| p.to_path_buf()));
        let (import, refresh) = (self.state.clone(), self.state.clone());
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .w(px(300.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::Search.el(px(14.), theme::text_faint()))
                    .child(self.search.clone()),
            )
            .child(self.version_filter.clone())
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme::text_muted())
                    .child(format!("{shown} of {total} games · {selected} ticked")),
            )
            .child(div().flex_1())
            .child(
                button("lib-import", "Import")
                    .icon(Icon::Upload)
                    .compact()
                    .tooltip("Add old output files or games exported from another library")
                    .on_click(move |_, _, cx| import.update(cx, |s, cx| s.import_games(cx))),
            )
            .child(
                icon_button("lib-refresh", Icon::Refresh)
                    .tooltip("Refresh")
                    .on_click(move |_, _, cx| {
                        refresh.update(cx, |s, cx| {
                            s.refresh_library();
                            cx.notify();
                        })
                    }),
            )
            .child(
                icon_button("lib-folder", Icon::Folder)
                    .tooltip("Open the library folder")
                    .on_click(move |_, _, _| {
                        if let Some(dir) = &folder
                            && let Err(err) = open::that_detached(dir)
                        {
                            log::error!("Could not open the library folder: {err}");
                        }
                    }),
            )
    }

    fn table(&self, games: &[&GameMeta], cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .h(px(32.))
            .border_b_1()
            .border_color(theme::line())
            .children(COLUMNS.iter().map(|(title, width)| {
                cell(*width)
                    .child(widgets::label(*title))
                    .into_any_element()
            }));
        let rows = games.iter().enumerate().map(|(index, game)| {
            let id = game.id;
            let ticked = state.library_selection.contains(&id);
            let Some(inputs) = self.rows.get(&id) else {
                return div().into_any_element();
            };
            let toggle = self.state.clone();
            let (f1, f2, export) = (self.state.clone(), self.state.clone(), self.state.clone());
            let delete = self.state.clone();
            let date = |d: Option<crate::data::Day>| d.map_or("-".to_owned(), |d| d.to_string());
            let actions: gpui::AnyElement = if self.confirm_delete == Some(id) {
                div()
                    .flex()
                    .gap_1()
                    .child(
                        button(ElementId::from(("confirm-del", id as u64)), "Delete")
                            .compact()
                            .danger()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.confirm_delete = None;
                                delete.update(cx, |s, cx| s.delete_game(id, cx));
                            })),
                    )
                    .child(
                        button(ElementId::from(("keep", id as u64)), "Keep")
                            .compact()
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_delete = None;
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .gap_1()
                    .child(
                        button(ElementId::from(("as-f1", id as u64)), "F1")
                            .compact()
                            .tooltip("Load as Data File 1")
                            .on_click(move |_, _, cx| {
                                f1.update(cx, |s, cx| s.load_into_slot(id, 0, cx))
                            }),
                    )
                    .child(
                        button(ElementId::from(("as-f2", id as u64)), "F2")
                            .compact()
                            .tooltip("Load as Data File 2")
                            .on_click(move |_, _, cx| {
                                f2.update(cx, |s, cx| s.load_into_slot(id, 1, cx))
                            }),
                    )
                    .child(
                        icon_button(ElementId::from(("export", id as u64)), Icon::Download)
                            .compact()
                            .tooltip("Export to a file")
                            .on_click(move |_, _, cx| {
                                export.update(cx, |s, cx| s.export_game(id, cx))
                            }),
                    )
                    .child(
                        icon_button(ElementId::from(("delete", id as u64)), Icon::Trash)
                            .compact()
                            .tooltip("Delete…")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.confirm_delete = Some(id);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            };
            let top = game
                .summary
                .top_producer
                .as_ref()
                .map_or("-".to_owned(), |(tag, share)| format!("{tag} {share:.0}%"));
            div()
                .id(ElementId::from(("game-row", id as u64)))
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .h(px(44.))
                .border_b_1()
                .border_color(theme::line())
                .bg(if ticked {
                    theme::accent().opacity(0.06)
                } else {
                    gpui::transparent_black()
                })
                .hover(|s| s.bg(theme::raised()))
                .child(
                    cell(COLUMNS[0].1).child(
                        div()
                            .id(ElementId::from(("tick", id as u64)))
                            .cursor_pointer()
                            .child(widgets::checkbox(
                                format!("game-{id}"),
                                ticked,
                                theme::accent(),
                            ))
                            .on_click(move |_, _, cx| {
                                toggle.update(cx, |s, cx| s.toggle_library_game(id, cx))
                            }),
                    ),
                )
                .child(cell(COLUMNS[1].1).child(inputs.name.clone()))
                .child(cell(COLUMNS[2].1).child(inputs.version.clone()))
                .child(
                    cell(COLUMNS[3].1)
                        .flex_col()
                        .items_start()
                        .child(
                            div()
                                .font_family(theme::MONO)
                                .text_size(px(12.))
                                .text_color(theme::text())
                                .whitespace_nowrap()
                                .child(format!(
                                    "{} → {}",
                                    date(game.first_day),
                                    date(game.last_day)
                                )),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme::text_faint())
                                .whitespace_nowrap()
                                .child(format!("{} days · {} nations", game.days, game.countries)),
                        ),
                )
                .child(
                    cell(COLUMNS[4].1)
                        .id(ElementId::from(("top", id as u64)))
                        .text_size(px(12.))
                        .text_color(theme::text())
                        .child(top)
                        .tooltip(widgets::Tooltip::text(
                            "Nation with the most military output over the game",
                        )),
                )
                .child(
                    cell(COLUMNS[5].1)
                        .id(ElementId::from(("mil", id as u64)))
                        .font_family(theme::MONO)
                        .text_size(px(12.))
                        .text_color(theme::text())
                        .child(axis::compact(game.summary.totals[0]))
                        .tooltip(widgets::Tooltip::text(format!(
                            "Produced over the whole game by all nations — military {}, naval \
                             {}, civilian {}. Peak military output on one day: {}",
                            axis::compact(game.summary.totals[0]),
                            axis::compact(game.summary.totals[1]),
                            axis::compact(game.summary.totals[2]),
                            axis::compact(game.summary.peak_daily_mil)
                        ))),
                )
                .child(
                    cell(COLUMNS[6].1)
                        .id(ElementId::from(("saved", id as u64)))
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(library::format_local(game.updated_at))
                        .tooltip(widgets::Tooltip::text(format!(
                            "First saved {} · from {} · {} KiB stored{}",
                            library::format_local(game.saved_at),
                            game.source_path,
                            game.stored_bytes / 1024,
                            if game.has_civ {
                                " · has civilian data"
                            } else {
                                ""
                            }
                        ))),
                )
                .child(cell(COLUMNS[7].1).child(inputs.notes.clone()))
                .child(cell(COLUMNS[8].1).child(actions))
                // Rows cascade in.
                .with_animation(
                    ElementId::from(("game-row-in", id as u64)),
                    Animation::new(
                        anim::MEDIUM + std::time::Duration::from_millis(18 * index.min(15) as u64),
                    )
                    .with_easing(stagger(index)),
                    |this, t| this.opacity(t),
                )
                .into_any_element()
        });
        widgets::card()
            .flex_1()
            .min_h(px(0.))
            .overflow_hidden()
            .child(
                div()
                    .id("games-hscroll")
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_col()
                    .overflow_x_scroll()
                    .child(
                        div()
                            .min_w(px(TABLE_MIN_WIDTH))
                            .w_full()
                            .flex_1()
                            .min_h(px(0.))
                            .flex()
                            .flex_col()
                            .child(header)
                            .child(
                                div()
                                    .id("games-scroll")
                                    .flex_1()
                                    .min_h(px(0.))
                                    .overflow_y_scroll()
                                    .children(rows),
                            ),
                    ),
            )
    }

    fn compare_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let selected = state.library_selection.len();
        let enough = selected >= 2;
        let from_start = self.from_start;
        let (by_country, by_group, save) =
            (self.state.clone(), self.state.clone(), self.state.clone());
        let clear = self.state.clone();
        let entity = cx.entity();
        widgets::card()
            .p_3()
            .flex_row()
            .items_center()
            .gap_3()
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::text())
                    .child(format!("Compare {selected} ticked games")),
            )
            .child(
                button("cmp-countries", "Nations")
                    .icon(Icon::Compare)
                    .primary()
                    .disabled(!enough)
                    .tooltip(if enough {
                        "Uses the nations selected in the Theatre"
                    } else {
                        "Tick at least two games"
                    })
                    .on_click(move |_, _, cx| {
                        by_country.update(cx, |s, cx| s.compare_library(false, from_start, cx))
                    }),
            )
            .child(
                button("cmp-factions", "Factions")
                    .icon(Icon::Users)
                    .disabled(!enough)
                    .tooltip(if enough {
                        "Uses the nations selected in the Theatre"
                    } else {
                        "Tick at least two games"
                    })
                    .on_click(move |_, _, cx| {
                        by_group.update(cx, |s, cx| s.compare_library(true, from_start, cx))
                    }),
            )
            .child(widgets::switch_row(
                "align-start",
                from_start,
                false,
                "Align by day since start",
                None,
                move |on, _, cx| {
                    entity.update(cx, |this, cx| {
                        this.from_start = on;
                        cx.notify();
                    })
                },
            ))
            .child(div().flex_1())
            .child(
                button("lib-clear", "Clear ticks")
                    .compact()
                    .ghost()
                    .disabled(selected == 0)
                    .on_click(move |_, _, cx| {
                        clear.update(cx, |s, cx| s.set_library_selection(Vec::new(), cx))
                    }),
            )
            .child(
                button("lib-save", "Save data files now")
                    .icon(Icon::Download)
                    .compact()
                    .tooltip("Store the files loaded as Data File 1 / 2")
                    .on_click(move |_, _, cx| save.update(cx, |s, cx| s.save_current_files(cx))),
            )
    }
}

/// Column titles and widths (`None` = take the remaining space).
const COLUMNS: [(&str, Option<f32>); 9] = [
    ("", Some(20.)),
    ("Name", None),
    ("Version", Some(76.)),
    ("Period", Some(164.)),
    ("Top producer", Some(84.)),
    ("Total MIL", Some(66.)),
    ("Saved", Some(104.)),
    ("Notes", None),
    ("", Some(136.)),
];
/// Below this width the table scrolls sideways instead of squeezing.
const TABLE_MIN_WIDTH: f32 = 1000.;

fn cell(width: Option<f32>) -> gpui::Div {
    let el = div().flex().items_center().overflow_hidden();
    match width {
        Some(w) => el.w(px(w)).flex_none(),
        None => el.flex_1().min_w(px(130.)),
    }
}

/// Easing that waits a little per row before fading in.
fn stagger(index: usize) -> impl Fn(f32) -> f32 {
    let total = anim::MEDIUM.as_secs_f32() + 0.018 * index.min(15) as f32;
    let delay = 0.018 * index.min(15) as f32 / total;
    move |t| anim::ease_out_cubic(((t - delay) / (1.0 - delay)).clamp(0.0, 1.0))
}

impl Render for LibraryPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_rows(window, cx);
        let state = self.state.read(cx);
        let versions = state.library_versions.clone();
        let mut options: Vec<SharedString> = vec!["All versions".into()];
        options.extend(versions.iter().map(|v| SharedString::from(v.clone())));
        options.push("(no version)".into());
        let selected = match &self.filter_version {
            None => 0,
            Some(v) if v.is_empty() => options.len() - 1,
            Some(v) => versions.iter().position(|x| x == v).map_or(0, |i| i + 1),
        };
        self.version_filter
            .update(cx, |d, cx| d.set(options, Some(selected), cx));

        let state = self.state.read(cx);
        let unavailable = state.library_error.clone();
        let games = state.library_games.clone();
        let query = self.search.read(cx).text().to_string();
        let visible = self.visible(&games, &query);
        let shown = visible.len();

        let body: gpui::AnyElement = if let Some(err) = unavailable {
            empty(Icon::Alert, "The game library could not be opened", err).into_any_element()
        } else if games.is_empty() {
            empty(
                Icon::Archive,
                "No games yet",
                "Every file you load, and every game the live dashboard watches, is saved here \
                 automatically."
                    .to_owned(),
            )
            .into_any_element()
        } else {
            div()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                .gap_3()
                .child(self.table(&visible, cx))
                .child(self.compare_bar(cx))
                .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .child(widgets::page_title(
                "Library",
                "Every game you have loaded, ready to reopen and compare.",
            ))
            .child(self.toolbar(shown, cx))
            .child(body)
    }
}

fn empty(icon: Icon, title: &'static str, text: String) -> impl IntoElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .child(icon.el(px(48.), theme::line_strong()))
        .child(
            div()
                .font_family(theme::DISPLAY)
                .text_size(px(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_muted())
                .child(title),
        )
        .child(
            div()
                .max_w(px(460.))
                .text_center()
                .text_size(px(13.))
                .text_color(theme::text_faint())
                .child(text),
        )
}
