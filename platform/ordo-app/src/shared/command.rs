//! The command structure (CMD-1…4, ADR-0031): the view *Führung* with the tree of
//! positions, their leaders, units and UHS, and the roster below; forms to create
//! positions, hand over the lead and assign UHS.

use std::sync::LazyLock;

use leptos::prelude::*;
use ordo_command::{
    Assigned, CommandStructure, LeaderSet, Position, PositionClosed, PositionCreated,
    PositionMoved, StructureCatalogue,
};

use crate::core::{self, Handle};
use crate::shared::text;
use crate::shell::ui::{Action, EditDialog, Icon, Suggestions};

// [impl->dsn~building-blocks~1]
/// What the structure's dialog is open for (ADR-0102): a new position (under a parent, or
/// at the top), its lead, a UHS under it, or its place under another (CMD-6); with the ID
/// of the button that opened it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum FormAsk {
    Create(Option<String>),
    Lead(String),
    Assign(String),
    Move(String),
    History(String),
    /// Its place on the map, in the dialog with the small map (ADR-0117).
    Place(String),
}

/// The dialog's state: what it is open for, and where the focus goes back.
#[derive(Clone, Copy)]
struct Asked(RwSignal<Option<FormAsk>>, RwSignal<String>);

impl Asked {
    fn open(self, ask: FormAsk, back: String) {
        self.1.set(back);
        self.0.set(Some(ask));
    }
}

/// Position kinds from the profile (`command/structure.toml`, checked at build time).
pub static STRUCTURE: LazyLock<StructureCatalogue> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/structure.json")))
        .expect("command structure was checked at build time")
});

/// The incident's command structure, computed from the shared events.
pub fn structure(core: Handle) -> CommandStructure {
    core.with_value(|c| CommandStructure::from_events(&c.events(ordo_command::COMPARTMENT)))
}

/// "Einsatzabschnitt EA 1 Nord": kind and name of a position.
pub fn position_title(p: &Position) -> String {
    format!("{} {}", STRUCTURE.label(&p.created.kind), p.created.name)
}

/// The open positions as choices (ID, title), in tree order.
pub fn position_choices(s: &CommandStructure) -> Vec<(String, String)> {
    s.open_positions()
        .into_iter()
        .map(|p| (p.created.position.clone(), position_title(p)))
        .collect()
}

/// One position and, nested, the positions reporting to it.
#[allow(clippy::too_many_arguments)]
fn position_item(
    core: Handle,
    revision: RwSignal<u64>,
    s: &CommandStructure,
    id: &str,
    aid_station_names: &std::collections::HashMap<String, String>,
    editable: bool,
    placed: &std::collections::BTreeSet<String>,
    asked: Asked,
) -> AnyView {
    let Some(p) = s.positions.get(id) else {
        return ().into_any();
    };
    let title = position_title(p);
    // [impl->dsn~org-chart~5]
    // The lead in one line (concept of 2026-11-29, A): the person, or that nobody leads
    // it; the word *Leitung* is read out, not shown.
    let leader = {
        let leader = p.leader().map(str::to_owned);
        crate::shell::profile::naming(move || {
            leader.as_deref().map_or_else(
                || text::leader_vacant().to_owned(),
                |l| crate::shell::profile::display_text(core, l),
            )
        })
    };
    // [impl->dsn~org-chart~5]
    // Units and UHS under a position: chips beside its subordinates (ADR-0106), each with
    // its icon and, for screen readers, its kind in words.
    let members: Vec<AnyView> = p
        .units
        .iter()
        .map(|u| ("unit", "truck", u.clone(), text::tab_resources()))
        .chain(p.aid_stations.iter().map(|u| {
            (
                "aid_station",
                "tent",
                aid_station_names
                    .get(u)
                    .cloned()
                    .unwrap_or_else(|| u.clone()),
                text::member_aid_station(),
            )
        }))
        .map(|(kind, icon, name, what)| {
            view! {
                <li class="position--member" data-member=kind>
                    <Icon name=icon />{name}<span class="visually-hidden">" · " {what}</span>
                </li>
            }
            .into_any()
        })
        .collect();
    let span = p
        .span_exceeded()
        .then(|| text::span_of_control(p.subordinates()));
    // [impl->dsn~command-and-space~3]
    // [impl->dsn~org-chart~5]
    // The position's actions, all behind its "⋯" (ADR-0102, ADR-0106): its lead, a
    // sub-position, a UHS under it, its place on the map (CMD-5), and closing it last. The
    // forms open in the dialog; the focus comes back to the "⋯".
    let slug = core::slug(id);
    let menu = format!("pos-{slug}");
    let back = format!("{menu}-button");
    let actions = editable.then(|| {
        let mut list = Vec::new();
        let (lead, sub, aid_station, close) =
            (id.to_owned(), id.to_owned(), id.to_owned(), id.to_owned());
        let moving = id.to_owned();
        let (b1, b2, b3, b4) = (back.clone(), back.clone(), back.clone(), back.clone());
        list.push(Action {
            text: text::position_action_lead(),
            label: text::leader_set_label(&title),
            quiet: false,
            run: Callback::new(move |()| asked.open(FormAsk::Lead(lead.clone()), b1.clone())),
        });
        list.push(Action {
            text: text::position_action_sub(),
            label: text::position_sub_label(&title),
            quiet: false,
            run: Callback::new(move |()| {
                asked.open(FormAsk::Create(Some(sub.clone())), b2.clone())
            }),
        });
        list.push(Action {
            text: text::position_action_aid_station(),
            label: text::aid_station_assign_label(&title),
            quiet: false,
            run: Callback::new(move |()| {
                asked.open(FormAsk::Assign(aid_station.clone()), b3.clone())
            }),
        });
        // [impl->dsn~org-chart~5]
        if !p.leaders.is_empty() {
            let (history, b5) = (id.to_owned(), back.clone());
            list.push(Action {
                text: text::position_action_history(),
                label: text::position_history_label(&title),
                quiet: false,
                run: Callback::new(move |()| {
                    asked.open(FormAsk::History(history.clone()), b5.clone())
                }),
            });
        }
        list.push(Action {
            text: text::position_action_move(),
            label: text::position_move_label(&title),
            quiet: false,
            run: Callback::new(move |()| asked.open(FormAsk::Move(moving.clone()), b4.clone())),
        });
        // [impl->dsn~command-and-space~3]
        // Its place on the map in the dialog, as an Auftrag's pin (ADR-0117).
        let (position, b6) = (id.to_owned(), back.clone());
        let on_map = placed.contains(&ordo_map::ObjectKind::Position.object_id(id));
        list.push(Action {
            text: if on_map {
                text::position_action_map_change()
            } else {
                text::position_action_map_set()
            },
            label: if on_map {
                text::position_map_change_label(&title)
            } else {
                text::position_map_set_label(&title)
            },
            quiet: false,
            run: Callback::new(move |()| asked.open(FormAsk::Place(position.clone()), b6.clone())),
        });
        list.push(Action {
            text: text::position_close(),
            label: text::position_close_label(&title),
            quiet: true,
            run: Callback::new(move |()| {
                let closed = PositionClosed {
                    position: close.clone(),
                };
                let _ = core::command_event(
                    core,
                    revision,
                    ordo_command::kinds::POSITION_CLOSED,
                    &closed.encode().unwrap_or_default(),
                );
            }),
        });
        let label = text::position_more_label(&title);
        view! {
            <div class="position__actions">
                <crate::shell::ui::MoreActions id=menu label actions=list menu_only=true />
            </div>
        }
    });
    let children: Vec<AnyView> = p
        .children
        .iter()
        .map(|child| {
            position_item(
                core,
                revision,
                s,
                child,
                aid_station_names,
                editable,
                placed,
                asked,
            )
        })
        .collect();
    let open = p.leader().is_none();
    let below = (!members.is_empty() || !children.is_empty()).then(|| {
        view! {
            <div class="position__below">
                {(!members.is_empty()).then(|| view! { <ul class="position__members">{members}</ul> })}
                {(!children.is_empty()).then(|| view! { <ul class="position-tree">{children}</ul> })}
            </div>
        }
    });
    view! {
        <li class="position" data-position=id.to_owned()>
            <div class="position__card">
                // [impl->dsn~org-chart~5]
                // The card's head: the kind's tactical sign, the kind in small type, the
                // "⋯"; below it the name across the full width, so it never breaks
                // within a word (concept of 2026-11-29, A).
                <div class="position__head">
                    {crate::shared::situation::position_sign(&p.created.kind).map(|sign| view! {
                        <span class="position__sign" aria-hidden="true" style:--sign=sign></span>
                    })}
                    <span class="position__kind">{STRUCTURE.label(&p.created.kind)}</span>
                    {actions}
                </div>
                <p class="position__title"><strong>{p.created.name.clone()}</strong></p>
                // Not led: said by an icon and the word, not by colour alone.
                <p class="position__leader" class:position__leader--open=open>
                    <Icon name=if open { "triangle-alert" } else { "user" } />
                    <span class="visually-hidden">{text::leader_label()} ": "</span>{leader}
                </p>
                {span.map(|s| view! { <p class="notice position__span">{s}</p> })}
                // Since when it is led and how often it was handed over; the history itself
                // opens in the dialog, so the tree keeps its size.
                {p.leaders.last().map(|last| {
                    let (history, back) = (id.to_owned(), back.clone());
                    let words = text::position_since(core::moment(last.at.wall_ms), p.leaders.len().saturating_sub(1) as i64);
                    let label = text::position_history_label(&title);
                    view! {
                        <p class="position__since">
                            <button type="button" class="link-button" aria-label=format!("{words} · {label}")
                                on:click=move |_| asked.open(FormAsk::History(history.clone()), back.clone())>
                                {words.clone()}
                            </button>
                        </p>
                    }
                })}
            </div>
            {below}
        </li>
    }
    .into_any()
}

// [impl->dsn~command-structure~2]
/// The view *Führung*: the command structure as a tree (CMD-3), the forms of the command,
/// and the roster below.
#[component]
pub fn LeadershipView(core: Handle, revision: RwSignal<u64>) -> impl IntoView {
    let editable = core::permitted(core, revision, core::permission::EDIT_UNITS);
    let tree = Memo::new(move |_| {
        revision.track();
        structure(core)
    });
    let aid_station_names = Memo::new(move |_| {
        revision.track();
        crate::med::aid_station::aid_station_list(core)
            .into_iter()
            .map(|u| (u.id, u.name))
            .collect::<std::collections::HashMap<_, _>>()
    });
    // What is on the map, for each position's action (ADR-0117).
    let placed = Memo::new(move |_| {
        revision.track();
        crate::shared::situation::placed_objects(core)
    });
    let asked = Asked(RwSignal::new(None), RwSignal::new(String::new()));
    view! {
        <section class="card" aria-labelledby="structure-title">
            <div class="section-head">
                <h2 id="structure-title" class="section-head__title">{text::structure_title()}</h2>
                <Show when=move || editable.get()>
                    <div class="section-head__action">
                        <button id="position-new" type="button" class="button button--small"
                            on:click=move |_| asked.open(FormAsk::Create(None), "position-new".to_owned())>
                            <crate::shell::ui::Icon name="plus" />{text::position_new()}
                        </button>
                    </div>
                </Show>
            </div>
            {move || {
                let s = tree.get();
                if s.roots.is_empty() {
                    return view! { <p>{text::structure_empty()}</p> }.into_any();
                }
                let names = aid_station_names.get();
                let editable = editable.get();
                let placed = placed.get();
                let items: Vec<AnyView> = s
                    .roots
                    .iter()
                    .map(|id| position_item(core, revision, &s, id, &names, editable, &placed, asked))
                    .collect();
                // [impl->dsn~org-chart~5]
                // An org chart where the card is wide enough, else an indented tree; a wide
                // chart scrolls within its own region, reachable by keyboard.
                view! {
                    <div class="org-chart" role="region" tabindex="0" aria-label=text::org_chart()>
                        <ul class="position-tree position-tree--root">{items}</ul>
                    </div>
                }
                .into_any()
            }}
            <Show when=move || editable.get()>
                <CommandForms core revision tree aid_station_names asked />
            </Show>
        </section>
    }
}

/// Creating positions (CMD-1), naming or handing over the lead (CMD-4), and putting a UHS
/// under a position (CMD-2). Outside the tree, so updates never wipe what is typed.
#[component]
fn CommandForms(
    core: Handle,
    revision: RwSignal<u64>,
    tree: Memo<CommandStructure>,
    aid_station_names: Memo<std::collections::HashMap<String, String>>,
    asked: Asked,
) -> impl IntoView {
    let Asked(ask, back) = asked;
    let close = Callback::new(move |()| ask.set(None));
    let choices = Memo::new(move |_| tree.with(position_choices));
    let people = Memo::new(move |_| {
        revision.track();
        core::incident_people(core)
    });
    // New position.
    let kind = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let parent = RwSignal::new(String::new());
    let created_error = RwSignal::new(None::<&'static str>);
    let create = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let parent_id = parent.get_untracked();
        let position = PositionCreated {
            position: String::new(),
            kind: kind.get_untracked(),
            name: name.get_untracked().trim().to_owned(),
            parent: (!parent_id.is_empty()).then_some(parent_id),
            service: None,
            organisation: None,
        };
        if position.check().is_err() {
            created_error.set(Some(text::position_missing()));
            return;
        }
        if core::create_position(core, revision, position).is_ok() {
            name.set(String::new());
            created_error.set(None);
            ask.set(None);
        }
    };
    // Leader.
    let lead_position = RwSignal::new(String::new());
    // UHS under a position.
    let aid_station = RwSignal::new(String::new());
    let aid_station_position = RwSignal::new(String::new());
    // Placed under another (CMD-6): where it is now, chosen among the allowed places.
    let moving = RwSignal::new(String::new());
    let move_parent = RwSignal::new(String::new());
    let places = Memo::new(move |_| {
        let id = moving.get();
        tree.with(|s| {
            s.places_for(&id)
                .into_iter()
                .map(|p| (p.created.position.clone(), position_title(p)))
                .collect::<Vec<_>>()
        })
    });
    // The dialog opens with the position it was opened at.
    Effect::new(move || match ask.get() {
        Some(FormAsk::Create(p)) => parent.set(p.unwrap_or_default()),
        Some(FormAsk::Lead(p)) => lead_position.set(p),
        Some(FormAsk::Assign(p)) => aid_station_position.set(p),
        Some(FormAsk::Move(p)) => {
            let now = tree.with_untracked(|s| s.positions.get(&p).and_then(|x| x.parent.clone()));
            moving.set(p);
            move_parent.set(now.unwrap_or_default());
        }
        Some(FormAsk::History(_) | FormAsk::Place(_)) | None => {}
    });
    // [impl->dsn~command-structure~2]
    let place = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let parent = move_parent.get_untracked();
        let m = PositionMoved {
            position: moving.get_untracked(),
            parent: (!parent.is_empty()).then_some(parent),
        };
        if core::command_event(
            core,
            revision,
            ordo_command::kinds::POSITION_MOVED,
            &m.encode().unwrap_or_default(),
        )
        .is_ok()
        {
            ask.set(None);
        }
    };
    let leader = RwSignal::new(String::new());
    let lead = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (position, who) = (
            lead_position.get_untracked(),
            leader.get_untracked().trim().to_owned(),
        );
        if position.is_empty() || who.is_empty() {
            return;
        }
        let set = LeaderSet {
            position,
            leader: who,
        };
        if core::command_event(
            core,
            revision,
            ordo_command::kinds::LEADER_SET,
            &set.encode().unwrap_or_default(),
        )
        .is_ok()
        {
            leader.set(String::new());
            ask.set(None);
        }
    };
    let assign = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let id = aid_station.get_untracked();
        if id.is_empty() {
            return;
        }
        let position = aid_station_position.get_untracked();
        let a = Assigned {
            unit: None,
            aid_station: Some(id),
            position: (!position.is_empty()).then_some(position),
        };
        if core::command_event(
            core,
            revision,
            ordo_command::kinds::ASSIGNED,
            &a.encode().unwrap_or_default(),
        )
        .is_ok()
        {
            ask.set(None);
        }
    };
    let title = Signal::derive(move || {
        match ask.get() {
            Some(FormAsk::Lead(_)) => text::leader_set(),
            Some(FormAsk::Assign(_)) => text::aid_station_assign(),
            Some(FormAsk::History(id)) => {
                return tree
                    .with(|s| s.positions.get(&id).map(position_title))
                    .map_or_else(
                        || text::position_action_history().to_owned(),
                        |t| text::position_history_label(&t),
                    );
            }
            Some(FormAsk::Place(id)) => {
                return tree
                    .with(|s| s.positions.get(&id).map(position_title))
                    .map_or_else(
                        || text::position_action_map_set().to_owned(),
                        |t| text::position_map_set_label(&t),
                    );
            }
            Some(FormAsk::Move(id)) => {
                return tree
                    .with(|s| s.positions.get(&id).map(position_title))
                    .map_or_else(
                        || text::position_move().to_owned(),
                        |t| text::position_move_label(&t),
                    );
            }
            _ => text::position_create(),
        }
        .to_owned()
    });
    let showing =
        move |which: fn(&FormAsk) -> bool| move || ask.with(|a| a.as_ref().is_some_and(which));
    let position_options = move |none: &'static str| {
        view! {
            <option value="">{none}</option>
            {move || choices.get().into_iter().map(|(id, title)| view! { <option value=id>{title}</option> }).collect_view()}
        }
    };
    view! {
        <EditDialog id="structure-form" open=Signal::derive(move || ask.with(Option::is_some)) on_close=close
            title back>
        <form class="form command-form" novalidate on:submit=create
            hidden=move || !showing(|a| matches!(a, FormAsk::Create(_)))()>
            <div class="form--inline">
                <div class="field">
                    <label for="position-kind">{text::position_kind()}</label>
                    <select id="position-kind" prop:value=move || kind.get() on:change=move |ev| kind.set(event_target_value(&ev))>
                        <option value="">{text::position_kind_choose()}</option>
                        {STRUCTURE.kinds.iter().map(|k| view! { <option value=k.id.clone()>{k.label.clone()}</option> }).collect_view()}
                    </select>
                </div>
                <div class="field">
                    <label for="position-name">{text::position_name()}</label>
                    <input id="position-name" type="text" autocomplete="off" bind:value=name />
                </div>
                <div class="field">
                    <label for="position-parent">{text::position_parent()}</label>
                    <select id="position-parent" prop:value=move || parent.get() on:change=move |ev| parent.set(event_target_value(&ev))>
                        {position_options(text::position_top())}
                    </select>
                </div>
            </div>
            <p role="alert" class="error">{move || created_error.get()}</p>
            <div class="row"><button type="submit" class="button">{text::position_create()}</button></div>
        </form>
        <form class="form command-form" novalidate on:submit=lead
            hidden=move || !showing(|a| matches!(a, FormAsk::Lead(_)))()>
            <div class="form--inline">
                <div class="field">
                    <label for="lead-position">{text::position()}</label>
                    <select id="lead-position" prop:value=move || lead_position.get() on:change=move |ev| lead_position.set(event_target_value(&ev))>
                        {position_options(text::position_choose())}
                    </select>
                </div>
                <div class="field">
                    <label for="lead-person">{text::leader_label()}</label>
                    <input id="lead-person" type="text" autocomplete="off" list="lead-people" bind:value=leader />
                    <Suggestions id="lead-people" values=people core />
                </div>
            </div>
            <div class="row"><button type="submit" class="button">{text::leader_set()}</button></div>
        </form>
        <form class="form command-form" novalidate on:submit=assign
            hidden=move || !showing(|a| matches!(a, FormAsk::Assign(_)))()>
            <div class="form--inline">
                <div class="field">
                    <label for="assign-aid-station">{text::aid_station_title()}</label>
                    <select id="assign-aid-station" prop:value=move || aid_station.get() on:change=move |ev| aid_station.set(event_target_value(&ev))>
                        <option value="">{text::aid_station_choose()}</option>
                        {move || aid_station_names.get().into_iter().map(|(id, name)| view! { <option value=id>{name}</option> }).collect_view()}
                    </select>
                </div>
                <div class="field">
                    <label for="assign-position">{text::position()}</label>
                    <select id="assign-position" prop:value=move || aid_station_position.get() on:change=move |ev| aid_station_position.set(event_target_value(&ev))>
                        {position_options(text::no_position())}
                    </select>
                </div>
            </div>
            <div class="row"><button type="submit" class="button">{text::aid_station_assign()}</button></div>
        </form>
        <form class="form command-form" novalidate on:submit=place
            hidden=move || !showing(|a| matches!(a, FormAsk::Move(_)))()>
            <div class="field">
                <label for="move-parent">{text::position_parent()}</label>
                <select id="move-parent" aria-describedby="move-parent-hint" prop:value=move || move_parent.get()
                    on:change=move |ev| move_parent.set(event_target_value(&ev))>
                    <option value="">{text::position_top()}</option>
                    {move || places.get().into_iter().map(|(id, title)| view! { <option value=id>{title}</option> }).collect_view()}
                </select>
                <p id="move-parent-hint" class="hint">{text::position_move_hint()}</p>
            </div>
            <div class="row"><button type="submit" class="button button--primary">{text::position_move()}</button></div>
        </form>
        // [impl->dsn~moments~2]
        // A position's handovers, oldest first, with day marks (ADR-0114).
        {move || ask.with(|a| match a {
            Some(FormAsk::History(id)) => tree.with(|s| s.positions.get(id).map(|p| {
                let entries: Vec<(u64, String, String)> = p
                    .leaders
                    .iter()
                    .map(|h| {
                        (
                            h.at.wall_ms,
                            text::handover(
                                h.from.as_deref().map(|f| crate::shell::profile::display_text(core, f)).as_deref(),
                                &crate::shell::profile::display_text(core, &h.to),
                            ),
                            crate::shell::profile::display_name(core, &h.by),
                        )
                    })
                    .collect();
                view! {
                    <ol class="history position-history">
                        {core::with_day_marks(entries, |e| e.0).into_iter().map(|(mark, (at, what, by))| view! {
                            {mark.map(|m| view! { <crate::shell::ui::DayMark at=m /> })}
                            <li><crate::shell::ui::Clock at /> " " {what} " · " {by}</li>
                        }).collect_view()}
                    </ol>
                }
            })),
            _ => None,
        })}
        // [impl->dsn~command-and-space~3]
        // Its place on the map as an Auftrag's pin (ADR-0117): the small map shows it and
        // moves it; "Pin speichern" keeps it, removing the pin and saving takes it off the
        // map. The map is made when the dialog opens for it.
        {move || match ask.get() {
            Some(FormAsk::Place(id)) => {
                let object = ordo_map::ObjectKind::Position.object_id(&id);
                let label = tree.with_untracked(|s| s.positions.get(&id).map(position_title)).unwrap_or_default();
                let pin = RwSignal::new(crate::shared::situation::placed_point(core, &object));
                let save = move |_| {
                    let done = match pin.get_untracked() {
                        Some(at) => crate::shared::situation::set_pin(core, revision, &object, &label, at),
                        None => {
                            crate::shared::situation::remove_pin(core, revision, &object);
                            true
                        }
                    };
                    if done {
                        ask.set(None);
                    }
                };
                Some(view! {
                    <div class="edit-dialog__part">
                        <crate::shared::situation::PinPicker core revision id="position-pin" pin />
                        <div class="row">
                            <button type="button" class="button button--primary" on:click=save>{text::pin_save()}</button>
                        </div>
                    </div>
                })
            }
            _ => None,
        }}
        </EditDialog>
    }
}
