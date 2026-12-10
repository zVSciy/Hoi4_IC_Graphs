//! Settings, including the DataCollection DLL manager.

use std::path::PathBuf;

use gpui::{
    AppContext, Context, ElementId, Entity, Focusable, FontWeight, SharedString, Subscription,
    Window, div, prelude::*, px,
};

use crate::{
    inject::{self, DllEntry, DllKind, DllSource},
    settings::GroupSetting,
    ui::{
        dialogs,
        icons::Icon,
        state::AppState,
        text_input::{InputEvent, TextInput},
        theme,
        widgets::{self, button, icon_button, switch_row},
    },
    update,
};

const SMOOTHING: [u32; 5] = [0, 7, 14, 30, 90];

struct GroupInputs {
    name: Entity<TextInput>,
    tags: Entity<TextInput>,
    _subscriptions: [Subscription; 2],
}

pub struct SettingsPage {
    state: Entity<AppState>,
    dlls: Vec<DllEntry>,
    /// A DLL picked with "Add DLL…" that still needs its version confirmed.
    pending_dll: Option<PathBuf>,
    pending_version: Entity<TextInput>,
    /// Result of the last DLL change (`true` = success).
    message: Option<(bool, SharedString)>,
    groups: Vec<GroupInputs>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsPage {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pending_version = cx.new(|cx| TextInput::new("1.15.4", window, cx).mono());
        Self {
            _subscriptions: vec![cx.observe(&state, |_, _, cx| cx.notify())],
            state,
            dlls: inject::catalog(DllKind::DataCollection),
            pending_dll: None,
            pending_version,
            message: None,
            groups: Vec::new(),
        }
    }

    /// Keeps one pair of inputs per custom group.
    fn sync_groups(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let groups = self.state.read(cx).settings.custom_groups.clone();
        self.groups.truncate(groups.len());
        for (i, group) in groups.iter().enumerate() {
            if let Some(inputs) = self.groups.get(i) {
                for (input, text) in [(&inputs.name, &group.name), (&inputs.tags, &group.tags)] {
                    if !input.read(cx).focus_handle(cx).is_focused(window) {
                        input.update(cx, |input, cx| input.set_text(text.clone(), cx));
                    }
                }
                continue;
            }
            let name = cx.new(|cx| {
                let mut input = TextInput::new("Group name", window, cx);
                input.set_text(group.name.clone(), cx);
                input
            });
            let tags = cx.new(|cx| {
                let mut input = TextInput::new("GER ITA JAP", window, cx).mono();
                input.set_text(group.tags.clone(), cx);
                input
            });
            let commit = |this: &mut Self, _, event: &InputEvent, cx: &mut Context<Self>| {
                if *event == InputEvent::Committed {
                    this.commit_groups(cx);
                }
            };
            self.groups.push(GroupInputs {
                _subscriptions: [cx.subscribe(&name, commit), cx.subscribe(&tags, commit)],
                name,
                tags,
            });
        }
    }

    fn commit_groups(&mut self, cx: &mut Context<Self>) {
        let groups: Vec<GroupSetting> = self
            .groups
            .iter()
            .map(|g| GroupSetting {
                name: g.name.read(cx).text().to_string(),
                tags: g.tags.read(cx).text().to_string(),
            })
            .collect();
        self.state.update(cx, |s, cx| {
            s.update_settings(cx, |st| st.custom_groups = groups)
        });
    }

    fn set_message(&mut self, ok: bool, message: impl Into<SharedString>) {
        self.message = Some((ok, message.into()));
    }

    fn dlls_changed(&mut self, cx: &mut Context<Self>) {
        self.dlls = inject::catalog(DllKind::DataCollection);
        self.state.update(cx, |s, cx| s.reload_versions(cx));
    }

    fn pick_dll(&mut self, cx: &mut Context<Self>) {
        let running = self
            .state
            .read(cx)
            .automation
            .game
            .as_ref()
            .and_then(|g| g.version.clone());
        cx.spawn(async move |this, cx| {
            let Some(path) = cx.background_spawn(async { dialogs::pick_dll() }).await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let version = inject::version_from_file_name(&path)
                    .or(running)
                    .unwrap_or_default();
                this.pending_version
                    .update(cx, |input, cx| input.set_text(version, cx));
                this.pending_dll = Some(path);
                cx.notify();
            });
        })
        .detach();
    }

    fn game_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let s = &state.settings;
        let running = state
            .automation
            .game
            .as_ref()
            .and_then(|g| g.version.clone());
        let status = match &running {
            Some(v) => format!("HOI4 {v} is running."),
            None if s.watch_game => "HOI4 is not running.".to_owned(),
            None => "HOI4 is not watched.".to_owned(),
        };
        let output = s.output_dir.as_ref().map_or_else(
            || "The HOI4 folder (a new output_<date>_<time>.txt every session)".to_owned(),
            |p| p.display().to_string(),
        );
        let watch = s.watch_game;
        let handle = self.state.clone();
        let set = move |change: fn(&mut crate::settings::Settings, bool)| {
            let handle = handle.clone();
            move |on: bool, _: &mut Window, cx: &mut gpui::App| {
                handle.update(cx, |st, cx| st.update_settings(cx, |s| change(s, on)))
            }
        };
        let (delay, choose, reset) = (self.state.clone(), self.state.clone(), self.state.clone());
        section(Icon::Crosshair, "HOI4 & data collection")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(13.))
                    .text_color(theme::text_muted())
                    .child(if running.is_some() {
                        widgets::pulse_dot("settings-game", theme::success()).into_any_element()
                    } else {
                        widgets::dot(theme::text_faint()).into_any_element()
                    })
                    .child(status),
            )
            .child(switch_row(
                "watch-game",
                watch,
                false,
                "Watch for HOI4 starting and stopping",
                None,
                set(|s, on| s.watch_game = on),
            ))
            .child(switch_row(
                "auto-version",
                s.auto_select_version,
                !watch,
                "Select the DataCollection version that matches the game",
                None,
                set(|s, on| s.auto_select_version = on),
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(switch_row(
                        "auto-inject",
                        s.auto_inject,
                        !watch,
                        "Start data collection automatically",
                        Some("Only a DLL made for the exact game version is ever used."),
                        set(|s, on| s.auto_inject = on),
                    ))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child("after"),
                    )
                    .child(widgets::stepper(
                        "inject-delay",
                        s.inject_delay_secs,
                        0,
                        600,
                        5,
                        " s",
                        !(watch && s.auto_inject),
                        move |v, _, cx| {
                            delay.update(cx, |st, cx| {
                                st.update_settings(cx, |s| s.inject_delay_secs = v)
                            })
                        },
                    )),
            )
            .child(switch_row(
                "auto-live",
                s.auto_live,
                !watch,
                "Open live monitoring once data collection runs",
                None,
                set(|s, on| s.auto_live = on),
            ))
            .child(
                field_row("Output folder")
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .font_family(theme::MONO)
                            .text_size(px(12.))
                            .text_color(theme::text())
                            .child(output),
                    )
                    .child(
                        button("output-choose", "Choose…")
                            .compact()
                            .tooltip("Only needed if your DataCollection writes somewhere else")
                            .on_click(move |_, _, cx| {
                                let handle = choose.clone();
                                cx.spawn(async move |cx| {
                                    let path = cx
                                        .background_spawn(async { dialogs::pick_output_folder() })
                                        .await;
                                    if let Some(path) = path {
                                        let _ = handle.update(cx, |st, cx| {
                                            st.update_settings(cx, |s| s.output_dir = Some(path))
                                        });
                                    }
                                })
                                .detach();
                            }),
                    )
                    .child(
                        button("output-default", "Default")
                            .compact()
                            .ghost()
                            .disabled(s.output_dir.is_none())
                            .on_click(move |_, _, cx| {
                                reset.update(cx, |st, cx| {
                                    st.update_settings(cx, |s| s.output_dir = None)
                                })
                            }),
                    ),
            )
    }

    fn dll_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let running = state
            .automation
            .game
            .as_ref()
            .and_then(|g| g.version.clone());
        let matched = state.automation.dll.clone();
        let rows = self.dlls.iter().map(|entry| {
            let version = entry.version.clone();
            let removable = matches!(entry.source, DllSource::Added(_));
            let path = match &entry.source {
                DllSource::Added(p) | DllSource::NextToExe(p) => p.display().to_string(),
                DllSource::BuiltIn => "embedded in the app".to_owned(),
            };
            let in_use = matched.as_deref() == Some(entry.version.as_str());
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .h(px(36.))
                .border_b_1()
                .border_color(theme::line())
                .child(
                    div()
                        .w(px(90.))
                        .font_family(theme::MONO)
                        .text_size(px(13.))
                        .text_color(theme::text())
                        .child(inject::version_label(&entry.version).to_owned()),
                )
                .child(widgets::badge(entry.source.label(), theme::text_muted()))
                .when(in_use, |this| {
                    this.child(widgets::badge("in use", theme::success()))
                })
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(11.))
                        .text_color(theme::text_faint())
                        .child(path),
                )
                .when(removable, |this| {
                    this.child(
                        icon_button(
                            ElementId::from((SharedString::from(format!("rm-{version}")), 0usize)),
                            Icon::Trash,
                        )
                        .compact()
                        .tooltip("Remove")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match inject::remove_dll(&version) {
                                Ok(()) => this.set_message(
                                    true,
                                    format!("Removed DataCollection {version}."),
                                ),
                                Err(err) => this.set_message(false, err),
                            }
                            this.dlls_changed(cx);
                        })),
                    )
                })
        });

        let pending: gpui::AnyElement = match &self.pending_dll {
            None => div()
                .flex()
                .gap_2()
                .child(
                    button("dll-add", "Add DLL…")
                        .icon(Icon::Plus)
                        .compact()
                        .on_click(cx.listener(|this, _, _, cx| this.pick_dll(cx))),
                )
                .child(
                    button("dll-folder", "Open DLL folder")
                        .icon(Icon::Folder)
                        .compact()
                        .ghost()
                        .on_click(|_, _, _| {
                            let dir = inject::user_dir(DllKind::DataCollection);
                            let _ = std::fs::create_dir_all(&dir);
                            if let Err(err) = open::that_detached(&dir) {
                                log::error!("Could not open {}: {err}", dir.display());
                            }
                        }),
                )
                .into_any_element(),
            Some(path) => div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_md()
                .bg(theme::ink())
                .border_1()
                .border_color(theme::accent().opacity(0.4))
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(format!("Add {}", path.display())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme::text_muted())
                                .child("for HOI4 version"),
                        )
                        .child(div().w(px(110.)).child(self.pending_version.clone()))
                        .child(button("dll-confirm", "Add").compact().primary().on_click(
                            cx.listener(|this, _, _, cx| {
                                let Some(path) = this.pending_dll.clone() else {
                                    return;
                                };
                                let version = this.pending_version.read(cx).text().to_string();
                                match inject::add_dll(&path, &version) {
                                    Ok(_) => {
                                        this.pending_dll = None;
                                        this.set_message(
                                            true,
                                            format!("Added DataCollection {version}."),
                                        );
                                        this.dlls_changed(cx);
                                    }
                                    Err(err) => this.set_message(false, err),
                                }
                                cx.notify();
                            }),
                        ))
                        .child(button("dll-cancel", "Cancel").compact().ghost().on_click(
                            cx.listener(|this, _, _, cx| {
                                this.pending_dll = None;
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element(),
        };

        section(Icon::Code, "DataCollection DLLs")
            .child(hint(
                "Automatic finds its way around new HOI4 versions by itself. If it ever \
                 cannot, add a DLL made for that version here; no new app build is needed.",
            ))
            .when_some(running, |this, version| {
                this.child(match &matched {
                    Some(dll) => {
                        div()
                            .text_size(px(13.))
                            .text_color(theme::success())
                            .child(format!(
                                "HOI4 {version} uses DataCollection: {}.",
                                inject::version_label(dll)
                            ))
                    }
                    None => div()
                        .text_size(px(13.))
                        .text_color(theme::danger())
                        .child(format!(
                            "There is no DataCollection DLL for HOI4 {version} yet. Add one below."
                        )),
                })
            })
            .child(
                div()
                    .id("dll-list")
                    .max_h(px(220.))
                    .overflow_y_scroll()
                    .rounded_md()
                    .border_1()
                    .border_color(theme::line())
                    .bg(theme::ink())
                    .children(rows),
            )
            .child(pending)
            .when_some(self.message.clone(), |this, (ok, message)| {
                this.child(
                    div()
                        .text_size(px(12.))
                        .text_color(if ok {
                            theme::success()
                        } else {
                            theme::danger()
                        })
                        .child(message),
                )
            })
    }

    fn library_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.state.read(cx).settings;
        let (auto, interval, every) = (self.state.clone(), self.state.clone(), self.state.clone());
        section(Icon::Archive, "Library & live monitoring")
            .child(switch_row(
                "auto-save",
                s.auto_save,
                false,
                "Save loaded files and live games in the library automatically",
                None,
                move |on, _, cx| {
                    auto.update(cx, |st, cx| st.update_settings(cx, |s| s.auto_save = on))
                },
            ))
            .child(
                field_row("Check the live file every").child(widgets::stepper(
                    "live-interval-setting",
                    s.live_interval_secs,
                    1,
                    3600,
                    1,
                    " s",
                    false,
                    move |v, _, cx| {
                        interval.update(cx, |st, cx| {
                            st.update_settings(cx, |s| s.live_interval_secs = v)
                        })
                    },
                )),
            )
            .child(
                field_row("Save a running game every").child(widgets::stepper(
                    "live-save-every",
                    s.live_save_every_secs,
                    5,
                    3600,
                    5,
                    " s",
                    !s.auto_save,
                    move |v, _, cx| {
                        every.update(cx, |st, cx| {
                            st.update_settings(cx, |s| s.live_save_every_secs = v)
                        })
                    },
                )),
            )
    }

    fn graphs_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let s = &state.settings;
        let names_hint = match state.names.from_game() {
            0 => format!("{} built-in nation names", state.names.len()),
            from_game => format!(
                "{} nation names: built-in plus {from_game} from your HOI4 installation",
                state.names.len()
            ),
        };
        let (names, colors, smooth) = (self.state.clone(), self.state.clone(), self.state.clone());
        let smoothing_labels: Vec<SharedString> = SMOOTHING
            .iter()
            .map(|&d| {
                if d <= 1 {
                    "Off".into()
                } else {
                    format!("{d} days").into()
                }
            })
            .collect();
        let smoothing_index = SMOOTHING
            .iter()
            .position(|&d| d == s.smoothing_days)
            .unwrap_or(0);
        section(Icon::ChartLine, "Graphs")
            .child(
                div()
                    .id("names-row")
                    .tooltip(widgets::Tooltip::text(names_hint))
                    .child(switch_row(
                        "country-names",
                        s.country_names,
                        false,
                        "Show nation names instead of tags",
                        None,
                        move |on, _, cx| {
                            names.update(cx, |st, cx| {
                                st.update_settings(cx, |s| s.country_names = on)
                            })
                        },
                    )),
            )
            .child(switch_row(
                "stable-colors",
                s.stable_colors,
                false,
                "Give each nation the same colour in every graph",
                None,
                move |on, _, cx| {
                    colors.update(cx, |st, cx| {
                        st.update_settings(cx, |s| s.stable_colors = on)
                    })
                },
            ))
            .child(
                field_row("Smoothing for new graphs").child(widgets::segmented(
                    "default-smoothing",
                    &smoothing_labels,
                    smoothing_index,
                    move |i, _, cx| {
                        smooth.update(cx, |st, cx| {
                            st.update_settings(cx, |s| s.smoothing_days = SMOOTHING[i])
                        })
                    },
                )),
            )
    }

    fn groups_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.state.read(cx).settings;
        let custom = s.use_custom_groups;
        let (mode, add) = (self.state.clone(), self.state.clone());
        let rows = self.groups.iter().enumerate().map(|(i, g)| {
            let remove = self.state.clone();
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(widgets::dot(theme::group_color(i, "")))
                .child(div().w(px(160.)).child(g.name.clone()))
                .child(div().flex_1().child(g.tags.clone()))
                .child(
                    icon_button(ElementId::from(("rm-group", i)), Icon::Trash)
                        .compact()
                        .tooltip("Remove group")
                        .on_click(move |_, _, cx| {
                            remove.update(cx, |st, cx| {
                                st.update_settings(cx, |s| {
                                    if i < s.custom_groups.len() {
                                        s.custom_groups.remove(i);
                                    }
                                })
                            })
                        }),
                )
        });
        section(Icon::Users, "Nation groups")
            .child(hint(
                "Groups decide the columns of the Theatre and what faction graphs add up. \
                 Nations in no group are listed under Other.",
            ))
            .child(widgets::segmented(
                "group-mode",
                &["Axis & Allies (built in)".into(), "My own groups".into()],
                usize::from(custom),
                move |i, _, cx| {
                    mode.update(cx, |st, cx| {
                        st.update_settings(cx, |s| s.use_custom_groups = i == 1)
                    })
                },
            ))
            .when(custom, |this| {
                this.child(div().flex().flex_col().gap_2().children(rows))
                    .child(
                        div().child(
                            button("add-group", "Add group")
                                .icon(Icon::Plus)
                                .compact()
                                .on_click(move |_, _, cx| {
                                    add.update(cx, |st, cx| {
                                        st.update_settings(cx, |s| {
                                            let n = s.custom_groups.len() + 1;
                                            s.custom_groups.push(GroupSetting {
                                                name: format!("Group {n}"),
                                                tags: String::new(),
                                            })
                                        })
                                    })
                                }),
                        ),
                    )
            })
    }

    fn updates_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let release = update::current_release();
        let (toggle, check) = (self.state.clone(), self.state.clone());
        section(Icon::Download, "Updates")
            .child(hint(match release {
                Some(tag) => format!("This is release {tag} (app {}).", env!("CARGO_PKG_VERSION")),
                None => format!(
                    "Development build (app {}); update checks need a release build.",
                    env!("CARGO_PKG_VERSION")
                ),
            }))
            .child(switch_row(
                "check-updates",
                state.settings.check_updates,
                false,
                "Check for a new release when the app starts",
                None,
                move |on, _, cx| {
                    toggle.update(cx, |st, cx| {
                        st.update_settings(cx, |s| s.check_updates = on)
                    })
                },
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        button("check-now", "Check now")
                            .icon(Icon::Refresh)
                            .compact()
                            .disabled(release.is_none())
                            .on_click(move |_, _, cx| {
                                check.update(cx, |s, cx| s.check_for_updates(cx))
                            }),
                    )
                    .child(
                        button("releases", "Releases page")
                            .icon(Icon::External)
                            .compact()
                            .ghost()
                            .on_click(|_, _, _| {
                                let _ = open::that_detached(update::RELEASES_PAGE);
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_muted())
                            .child(state.update_status.clone()),
                    ),
            )
    }
}

fn section(icon: Icon, title: &'static str) -> gpui::Div {
    widgets::card().p_5().gap_3().child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .pb_1()
            .child(icon.el(px(16.), theme::accent_text()))
            .child(
                div()
                    .font_family(theme::DISPLAY)
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text())
                    .child(title),
            ),
    )
}

fn hint(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .text_size(px(12.))
        .text_color(theme::text_faint())
        .child(text.into())
}

fn field_row(label: &'static str) -> gpui::Div {
    div().flex().items_center().gap_3().py_1().child(
        div()
            .w(px(200.))
            .flex_none()
            .text_size(px(13.))
            .text_color(theme::text())
            .child(label),
    )
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_groups(window, cx);
        div()
            .id("settings-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div().w_full().flex().justify_center().p_6().child(
                    div()
                        .w_full()
                        .max_w(px(820.))
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(widgets::page_title(
                            "Settings",
                            "Game integration, library, graphs and groups.",
                        ))
                        .child(self.game_section(cx))
                        .child(self.dll_section(cx))
                        .child(self.library_section(cx))
                        .child(self.graphs_section(cx))
                        .child(self.groups_section(cx))
                        .child(self.updates_section(cx)),
                ),
            )
    }
}
