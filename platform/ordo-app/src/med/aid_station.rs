//! The aid stations (UHS) as the incident command sets them up and sees them
//! (UHS-1, UHS-4, UHS-11, ADR-0086): the list on *Vorbereitung – Einsatzmittel* with each
//! UHS's details panel and the form for a new one, and the counts per UHS on the situation
//! page. The UHS module itself only reads them ([`crate::med::places`]).

use leptos::prelude::*;
use ordo_contracts::TriageCategory::{self, Expectant, Immediate, Minor, Uninjured, Urgent};
use ordo_med_patients::{self as med, AidStationCreated};

use crate::core::{self, Handle};
use crate::med::text;
use crate::med::triage::CATEGORIES;

/// The aid stations of the incident (from the shared compartment).
pub(crate) fn aid_station_list(core: Handle) -> Vec<AidStationCreated> {
    core.with_value(|c| {
        let events = c.events(med::AID_STATION_COMPARTMENT);
        med::aid_station_list(&events)
    })
}

/// What someone types into the UHS dialog: one draft for the list's one dialog, filled
/// with the UHS's values when the dialog opens, and kept while the list updates.
#[derive(Clone, Copy)]
struct AidStationDraft {
    name: RwSignal<String>,
    capacity: RwSignal<String>,
    person: RwSignal<String>,
    organisation: RwSignal<String>,
    service: RwSignal<String>,
    /// Its strength as a unit.
    strength: crate::shared::units::StrengthDraft,
    /// Capacity per category, in the order of [`CAPACITY_CATEGORIES`].
    capacities: [RwSignal<String>; 5],
    /// Where the person being added to the staff is assigned already (UNIT-8).
    elsewhere: RwSignal<Vec<ordo_units::Post>>,
    /// Whether the details were saved since the last change: said after the dialog's
    /// content is rebuilt with the saved values.
    saved: RwSignal<bool>,
}

/// The triage categories a UHS can keep capacity and places for (UHS-13): all but the
/// deceased, who take no treatment place.
const CAPACITY_CATEGORIES: [TriageCategory; 5] = [Immediate, Urgent, Minor, Expectant, Uninjured];

impl AidStationDraft {
    fn new() -> Self {
        Self {
            name: RwSignal::new(String::new()),
            capacity: RwSignal::new(String::new()),
            person: RwSignal::new(String::new()),
            organisation: RwSignal::new(String::new()),
            service: RwSignal::new(String::new()),
            strength: crate::shared::units::StrengthDraft::new(None, &Default::default()),
            capacities: CAPACITY_CATEGORIES.map(|_| RwSignal::new(String::new())),
            elsewhere: RwSignal::new(Vec::new()),
            saved: RwSignal::new(false),
        }
    }

    /// Fills the draft with the current values of a UHS.
    fn fill(&self, name: &str, capacity: u32, details: &med::AidStationDetails) {
        self.name.set(name.to_owned());
        self.capacity.set(capacity.to_string());
        self.person.set(String::new());
        self.organisation
            .set(details.organisation.clone().unwrap_or_default());
        self.service
            .set(details.service.clone().unwrap_or_default());
        self.strength.fill(details.strength, &details.special);
        for (c, value) in CAPACITY_CATEGORIES.into_iter().zip(self.capacities) {
            value.set(
                details
                    .capacities
                    .get(&c)
                    .map(ToString::to_string)
                    .unwrap_or_default(),
            );
        }
        self.elsewhere.set(Vec::new());
        self.saved.set(false);
    }
}

// [impl->dsn~crews-from-register~2]
/// A UHS staff entry (a user ID or name) as a person: the helper whose account it is, if
/// the register names one (HELP-2).
fn staff_member(core: Handle, entry: &str) -> crate::shared::units::Who {
    let helper = crate::shared::helpers::register(core)
        .and_then(|r| r.of_account(entry).map(|h| h.id.clone()));
    crate::shared::units::Who {
        name: entry.to_owned(),
        helper,
        account: Some(entry.to_owned()),
    }
}

// [impl->dsn~uhs-details~4]
/// Name, capacity, place on the situation map and assigned staff of one UHS (UHS-1), in
/// the list's edit dialog.
#[component]
fn AidStationDetailsPanel(
    core: Handle,
    revision: RwSignal<u64>,
    id: String,
    name: String,
    /// Its capacity now: a change sets its places again (ADR-0086).
    capacity: u32,
    details: med::AidStationDetails,
    draft: AidStationDraft,
    /// Patients in it now, from the counts: a UHS with patients is not closed (UHS-17).
    #[prop(into)]
    patients: Signal<u32>,
    /// Closes the dialog.
    on_done: Callback<()>,
) -> impl IntoView {
    let AidStationDraft {
        name: new_name,
        capacity: cap,
        person,
        organisation,
        service,
        strength,
        capacities,
        elsewhere,
        saved,
    } = draft;
    let slug = core::slug(&id);
    let staff = details.staff.clone();
    let people = Memo::new(move |_| {
        revision.track();
        core::incident_people(core)
    });
    let error = RwSignal::new(None::<String>);
    let current_capacity = capacity;
    // How the capacity is split, as typed: places by category and the rest for any.
    let split = Memo::new(move |_| {
        let total = cap.get().trim().parse::<u32>().ok()?;
        let kept: u32 = capacities
            .iter()
            .filter_map(|c| c.get().trim().parse::<u32>().ok())
            .sum();
        Some((kept, total))
    });
    // Changed since opened or last saved: closing the dialog saves it (dsn edit-dialog).
    let changed_here = RwSignal::new(false);
    // [impl->dsn~uhs-capacity-by-category~2]
    // More places by category than the capacity: those fields are invalid while typed.
    let exceeded = Memo::new(move |_| split.get().is_some_and(|(kept, total)| kept > total));
    let save = {
        let (id, current_name) = (id.clone(), name.clone());
        Callback::new(move |()| -> bool {
            // [impl->dsn~uhs-capacity-by-category~2]
            // The capacity is the whole; places per category, if given, fit in it.
            let capacity = match cap.get_untracked().trim().parse::<u32>() {
                Ok(n) if n > 0 => n,
                _ => {
                    error.set(Some(text::aid_station_capacity_number().to_owned()));
                    return false;
                }
            };
            let mut by_category = std::collections::BTreeMap::new();
            for (category, value) in CAPACITY_CATEGORIES.into_iter().zip(capacities) {
                let value = value.get_untracked();
                if value.trim().is_empty() {
                    continue;
                }
                match value.trim().parse::<u32>() {
                    Ok(0) => {}
                    Ok(n) => {
                        by_category.insert(category, n);
                    }
                    Err(_) => {
                        error.set(Some(text::aid_station_capacity_number().to_owned()));
                        return false;
                    }
                }
            }
            let kept = by_category.values().sum::<u32>();
            if kept > capacity {
                error.set(Some(text::aid_station_places_exceed(kept, capacity)));
                return false;
            }
            let chosen = new_name.get_untracked().trim().to_owned();
            if chosen.is_empty() {
                error.set(Some(text::aid_station_name_needed().to_owned()));
                return false;
            }
            // [impl->dsn~uhs-as-unit~1]
            // Its strength as a unit, or none, and its special functions.
            let (reported, special) = match strength.read() {
                Ok(read) => read,
                Err(e) => {
                    error.set(Some(e.to_owned()));
                    return false;
                }
            };
            let was = (
                details.organisation.clone().unwrap_or_default(),
                details.service.clone().unwrap_or_default(),
                details.strength,
            );
            let now = (
                organisation.get_untracked().trim().to_owned(),
                service.get_untracked(),
                reported,
            );
            let update = med::AidStationUpdated {
                id: id.clone(),
                // Only a changed name is sent: the log then shows the renaming.
                name: (chosen != current_name).then_some(chosen),
                // The place is the UHS on the situation map (ADR-0064); a location text
                // written before stays as it is.
                location: None,
                capacity: Some(capacity),
                staff: None,
                // Only what changed is sent, as for the name.
                organisation: (now.0 != was.0).then(|| now.0.clone()),
                service: (now.1 != was.1).then(|| now.1.clone()),
                strength: (now.2 != was.2)
                    .then_some(now.2.map(|s| [s.leaders, s.sub_leaders, s.crew])),
                // [impl->dsn~detailed-strength~1]
                unit_leaders: (now.2.map(|s| s.unit_leaders) != was.2.map(|s| s.unit_leaders))
                    .then(|| now.2.map_or(0, |s| s.unit_leaders)),
                special: (special != details.special).then(|| special.clone()),
                capacities: (by_category != details.capacities).then(|| by_category.clone()),
            };
            if let Err(e) = core::update_aid_station(core, revision, &update) {
                error.set(Some(e));
                return false;
            }
            // [impl->dsn~treatment-places~3]
            // The places follow the capacity: per category and the rest for any, or one per
            // patient.
            let changed = update.capacities.is_some() || capacity != current_capacity;
            let placed = match (changed, by_category.is_empty()) {
                (false, _) => Ok(()),
                (true, false) => {
                    core::set_category_places(core, revision, &id, &by_category, capacity)
                }
                (true, true) => core::set_places(core, revision, &id, capacity),
            };
            match placed {
                Ok(()) => {
                    error.set(None);
                    changed_here.set(false);
                    saved.set(true);
                    true
                }
                Err(e) => {
                    error.set(Some(e));
                    false
                }
            }
        })
    };
    // [impl->dsn~edit-dialog~4]
    crate::shell::ui::PendingSaves::register(Callback::new(move |()| {
        !changed_here.get_untracked() || save.run(())
    }));
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        save.run(());
    };
    let edited_now = move |_| {
        saved.set(false);
        changed_here.set(true);
    };
    let commit = {
        let (id, staff) = (id.clone(), staff.clone());
        Callback::new(move |who: String| {
            let mut list = staff.clone();
            // Moved here while on the list already: kept once.
            list.retain(|s| !ordo_units::same_person(s, &who));
            list.push(who);
            let update = med::AidStationUpdated {
                id: id.clone(),
                staff: Some(list),
                ..Default::default()
            };
            if core::update_aid_station(core, revision, &update).is_ok() {
                person.set(String::new());
                elsewhere.set(Vec::new());
            }
        })
    };
    let here = med::aid_station_post(&id, &name);
    // [impl->dsn~double-booking~1]
    // Someone on a crew or another UHS is moved here, not counted twice (UNIT-8).
    // Adds the person typed; false while it waits for the question whether to move them.
    let add_person = {
        let here = here.clone();
        Callback::new(move |()| -> bool {
            let who = person.get_untracked().trim().to_owned();
            if who.is_empty() {
                return true;
            }
            let away = staff_member(core, &who).elsewhere(core, &here);
            if away.is_empty() {
                commit.run(who);
                true
            } else {
                elsewhere.set(away);
                false
            }
        })
    };
    // [impl->dsn~edit-dialog~4]
    // A person typed and not yet added is added when the dialog closes.
    crate::shell::ui::PendingSaves::register(add_person);
    let add = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        add_person.run(());
    };
    let on_move = Callback::new(move |()| {
        let who = person.get_untracked().trim().to_owned();
        crate::shared::units::move_away(
            core,
            revision,
            &staff_member(core, &who),
            &elsewhere.get_untracked(),
        );
        commit.run(who);
    });
    let members = staff
        .iter()
        .enumerate()
        .map(|(i, member)| {
            let (id, staff) = (id.clone(), staff.clone());
            let shown = crate::shell::profile::display_text(core, member);
            // [impl->dsn~icon-rules~1]
            let remove = Callback::new(move |()| {
                let mut list = staff.clone();
                list.remove(i);
                let update = med::AidStationUpdated {
                    id: id.clone(),
                    staff: Some(list),
                    ..Default::default()
                };
                if core::update_aid_station(core, revision, &update).is_ok() {
                    let back = med::AidStationUpdated {
                        id: id.clone(),
                        staff: Some(staff.clone()),
                        ..Default::default()
                    };
                    crate::shell::ui::offer_undo(text::removed(&shown), move || {
                        let _ = core::update_aid_station(core, revision, &back);
                    });
                }
            });
            let name = {
                let member = member.clone();
                crate::shell::profile::naming(move || {
                    crate::shell::profile::display_text(core, &member)
                })
            };
            view! {
                <li class="staff-member">
                    <strong>{name}</strong>
                    <crate::shell::ui::IconButton icon="trash-2" word=text::crew_remove() quiet=true
                        label=text::staff_remove_label(member) on_click=remove />
                </li>
            }
        })
        .collect_view();
    let part = |key: &str| format!("aid-station-part-{key}-{slug}");
    view! {
        <div class="edit-dialog__columns">
            <section class="edit-dialog__part" aria-labelledby=part("data")>
                <h3 id=part("data")>{text::aid_station_data()}</h3>
                    <form class="form" novalidate on:submit=submit on:input=edited_now on:change=edited_now>
                        <div class="field">
                            <label for=format!("aid-station-name-{slug}")>{text::aid_station_name()}</label>
                            <input id=format!("aid-station-name-{slug}") type="text" autocomplete="off" bind:value=new_name />
                        </div>
                        <div class="field field--small">
                            <label for=format!("aid-station-capacity-{slug}")>{text::aid_station_capacity()}</label>
                            <input id=format!("aid-station-capacity-{slug}") type="text" inputmode="numeric" autocomplete="off" bind:value=cap />
                        </div>
                        <div class="field">
                            <label for=format!("aid-station-organisation-{slug}")>{text::unit_organisation()}</label>
                            <input id=format!("aid-station-organisation-{slug}") type="text" autocomplete="off" bind:value=organisation />
                        </div>
                        <div class="field">
                            <label for=format!("aid-station-service-{slug}")>{text::unit_service()}</label>
                            <select id=format!("aid-station-service-{slug}") prop:value=move || service.get() on:change=move |ev| service.set(event_target_value(&ev))>
                                <option value="">{text::no_service()}</option>
                                {crate::shared::units::CATALOGUE.services.iter().map(|s| view! { <option value=s.id.clone()>{s.label.clone()}</option> }).collect_view()}
                            </select>
                        </div>
                        <crate::shared::units::StrengthFields draft=strength prefix=format!("aid-station-{slug}") title=text::aid_station_strength()
                            detailed=Signal::derive(move || { revision.track(); crate::shared::units::detailed(core) }) />
                        <p id=format!("aid-station-strength-hint-{slug}") class="hint">{text::aid_station_strength_hint()}</p>
                        <fieldset class="choices strength-input" aria-describedby=format!("aid-station-capacities-hint-{slug}")>
                            <legend>{text::aid_station_capacities_legend()}</legend>
                            {CAPACITY_CATEGORIES
                                .into_iter()
                                .zip(capacities)
                                .map(|(category, value)| {
                                    let id = format!("aid-station-capacity-{}-{slug}", core::slug(text::label(category)));
                                    // Only a field with places marks the excess.
                                    let invalid = move || exceeded.get() && !value.with(|v| v.trim().is_empty() || v.trim() == "0");
                                    view! {
                                        <div class="field field--small" class:field--invalid=invalid>
                                            <label for=id.clone()>{text::label(category)}</label>
                                            <input id=id type="text" inputmode="numeric" autocomplete="off" bind:value=value
                                                title=text::description(category)
                                                aria-invalid=move || invalid().then_some("true") />
                                        </div>
                                    }
                                })
                                .collect_view()}
                        </fieldset>
                        <p id=format!("aid-station-capacities-hint-{slug}") class="hint">
                            {text::aid_station_capacities_hint()} " "
                            {move || split.get().map(|(kept, total)| text::aid_station_places_split(kept, total))}
                        </p>
                        <div class="actions">
                            <button type="submit" class="button">{text::aid_station_save()}</button>
                            <p role="status" class="hint">{move || saved.get().then_some(text::saved())}</p>
                        </div>
                    </form>
                <p role="alert" class="error">{move || error.get()}</p>
            </section>
            <section class="edit-dialog__part" aria-labelledby=part("place")>
                <h3 id=part("place")>{text::aid_station_on_map()}</h3>
                <AidStationOnMap core revision id=id.clone() name=name.clone() written=details.location.clone() />
            </section>
            <section class="edit-dialog__part" aria-labelledby=part("staff")>
                <h3 id=part("staff")>{text::aid_station_staff()}</h3>
                {if staff.is_empty() {
                    view! { <p class="hint">{text::aid_station_staff_none()}</p> }.into_any()
                } else {
                    view! { <ul class="crew-list">{members}</ul> }.into_any()
                }}
                <form class="form form--inline" novalidate on:submit=add>
                    <div class="field">
                        <label for=format!("aid-station-staff-{slug}")>{text::crew_member()}</label>
                        <input id=format!("aid-station-staff-{slug}") type="text" autocomplete="off"
                            list=format!("aid-station-staff-{slug}-people") bind:value=person />
                        <crate::shell::ui::Suggestions id=format!("aid-station-staff-{slug}-people") values=people core />
                    </div>
                    <button type="submit" class="button button--small">{text::aid_station_staff_add()}</button>
                </form>
                <crate::shared::units::AssignedElsewhere person elsewhere here=here.label.clone() on_move />
            </section>
        </div>
        <CloseAidStation core revision id=id.clone() name=name.clone() patients on_done />
    }
}

// [impl->dsn~uhs-closing~1]
/// Closes a UHS that holds no patients (UHS-17), after asking once more. With patients in
/// it, the button is off and says why.
#[component]
fn CloseAidStation(
    core: Handle,
    revision: RwSignal<u64>,
    id: String,
    name: String,
    patients: Signal<u32>,
    /// Closes the dialog it sits in, with the UHS.
    on_done: Callback<()>,
) -> impl IntoView {
    let asking = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let slug = core::slug(&id);
    let hint = format!("aid-station-close-hint-{slug}");
    let confirm = {
        let id = id.clone();
        move |_| match core::close_aid_station(core, revision, &id) {
            Ok(()) => {
                asking.set(false);
                on_done.run(());
            }
            Err(e) => error.set(Some(e)),
        }
    };
    view! {
        <div class="danger-zone">
            <h3>{text::aid_station_close_title()}</h3>
            <p id=hint.clone() class="hint">{move || match patients.get() {
                0 => text::aid_station_close_hint().to_owned(),
                n => text::aid_station_close_blocked(n),
            }}</p>
            <Show when=move || !asking.get()>
                <button type="button" class="button button--small button--danger" disabled={move || patients.get() > 0}
                    aria-describedby=hint.clone() on:click=move |_| asking.set(true)>
                    {text::aid_station_close()}
                </button>
            </Show>
            <Show when=move || asking.get()>
                <p role="alert">{text::aid_station_close_question(&name)}</p>
                <div class="actions">
                    <button type="button" class="button button--small button--danger" on:click=confirm.clone()>{text::aid_station_close_confirm()}</button>
                    <button type="button" class="button button--small button--quiet" on:click=move |_| asking.set(false)>{text::cancel()}</button>
                </div>
            </Show>
            <p role="alert" class="error">{move || error.get()}</p>
        </div>
    }
}

// [impl->dsn~uhs-details~4]
/// Where a UHS is: its place on the situation map, and a location text written before
/// (kept, events are never changed). The incident command sets or moves the place here, as
/// an Auftrag's pin (ADR-0117): the small map opens in the dialog, "Pin speichern" keeps it.
#[component]
fn AidStationOnMap(
    core: Handle,
    revision: RwSignal<u64>,
    id: String,
    name: String,
    written: Option<String>,
) -> impl IntoView {
    let object = ordo_map::ObjectKind::AidStation.object_id(&id);
    let at = Memo::new({
        let object = object.clone();
        move |_| {
            revision.track();
            crate::shared::situation::placed_point(core, &object)
        }
    });
    let may_place = Memo::new(move |_| {
        revision.track();
        core.with_value(|c| {
            c.may(core::permission::VIEW_SITUATION) && c.may(core::permission::EDIT_UNITS)
        })
    });
    let placing = RwSignal::new(false);
    let name = StoredValue::new(name);
    let object = StoredValue::new(object);
    let slug = core::slug(&id);
    let opener = format!("aid-station-place-{slug}");
    let visible = move || {
        if at.get().is_some() {
            text::aid_station_move_on_map()
        } else {
            text::aid_station_place_on_map()
        }
    };
    let picker = move || {
        let pin = RwSignal::new(at.get_untracked());
        let back = opener.clone();
        let done = move || {
            placing.set(false);
            // The button comes back with the next render.
            let back = back.clone();
            crate::shell::views::after_render(move || crate::shell::views::focus(&back));
        };
        let done2 = done.clone();
        let save = move |_| {
            let ok = match pin.get_untracked() {
                Some(point) => name.with_value(|n| {
                    object.with_value(|o| {
                        crate::shared::situation::set_pin(core, revision, o, n, point)
                    })
                }),
                None => {
                    object.with_value(|o| crate::shared::situation::remove_pin(core, revision, o));
                    true
                }
            };
            if ok {
                done();
            }
        };
        view! {
            <div class="aid-station-on-map__picker">
                <crate::shared::situation::PinPicker core revision id=format!("aid-station-pin-{}", core::slug(&id)) pin />
                <div class="actions">
                    <button type="button" class="button button--primary" on:click=save>{text::pin_save()}</button>
                    <button type="button" class="button button--quiet" on:click=move |_| done2()>{text::cancel()}</button>
                </div>
            </div>
        }
    };
    let id_for_button = format!("aid-station-place-{slug}");
    view! {
        <p class="aid-station-on-map">
            {text::aid_station_on_map()} ": "
            <span class="aid-station-on-map__at">{move || at.get().map_or_else(
                || text::aid_station_not_on_map().to_owned(),
                |[lon, lat]| format!("{lat:.5}, {lon:.5}"),
            )}</span>
        </p>
        {written.filter(|w| !w.is_empty()).map(|w| view! {
            <p class="hint">{text::aid_station_location()} ": " {w}</p>
        })}
        <Show when=move || may_place.get() && !placing.get()>
            <button type="button" id=id_for_button.clone() class="button button--small"
                aria-label=move || name.with_value(|n| text::aid_station_place_label(visible(), n))
                on:click=move |_| placing.set(true)>
                <crate::shell::ui::Icon name="map-pin" />{visible}
            </button>
        </Show>
        <Show when=move || placing.get()>{picker.clone()}</Show>
    }
}

/// How many UHS there are (ADR-0105).
pub(crate) fn aid_station_count(core: Handle) -> usize {
    core.with_value(|c| med::aid_station_list(&c.events(med::AID_STATION_COMPARTMENT)).len())
}

/// The form that sets up a UHS, in the list's "+" dialog (ADR-0105).
pub(crate) fn aid_station_create(core: Handle, revision: RwSignal<u64>) -> AnyView {
    view! { <NewAidStationForm core revision /> }.into_any()
}

// [impl->dsn~uhs-resources~3]
// [impl->dsn~uhs-registry~2]
// [impl->dsn~resource-kinds~1]
/// The UHS in the list of Einsatzmittel (UHS-1, UHS-11, ADR-0086, ADR-0105): each as an item
/// of the same shape as a unit, with its staff, and its details (location, capacity, places,
/// staff) in the list's dialog. The only place where a UHS is set up or changed.
pub(crate) fn aid_station_items(
    core: Handle,
    revision: RwSignal<u64>,
    editable: Memo<bool>,
    shown: Signal<bool>,
) -> (AnyView, AnyView) {
    let rows = Memo::new(move |_| {
        revision.track();
        core.with_value(|c| {
            let events = c.events(med::AID_STATION_COMPARTMENT);
            let details = med::aid_station_details(&events);
            let counts = med::latest_counts(&events);
            med::aid_station_list(&events)
                .into_iter()
                .map(|u| {
                    let d = details.get(&u.id).cloned().unwrap_or_default();
                    let held: u32 = counts
                        .get(&u.id)
                        .map_or(0, |c| CATEGORIES.iter().map(|k| c.get(*k)).sum());
                    (u.id, u.name, u.capacity, d, held)
                })
                .collect::<Vec<_>>()
        })
    });
    // [impl->dsn~edit-dialog~4]
    // One dialog for the list: the UHS being edited, as the dialog shows it, changes only
    // when that UHS changes; the list may update under it.
    let draft = AidStationDraft::new();
    let editing = RwSignal::new(None::<String>);
    let back = RwSignal::new(String::new());
    let edited = Memo::new(move |_| {
        let id = editing.get()?;
        rows.with(|r| {
            r.iter()
                .find(|row| row.0 == id)
                .map(|(id, name, capacity, details, _)| {
                    (id.clone(), name.clone(), *capacity, details.clone())
                })
        })
    });
    let held = Memo::new(move |_| {
        editing
            .get()
            .and_then(|id| rows.with(|r| r.iter().find(|row| row.0 == id).map(|row| row.4)))
            .unwrap_or(0)
    });
    let close = Callback::new(move |()| editing.set(None));
    let items = view! {
        {move || {
            let rows = rows.get();
            crate::shell::views::keep_focus();
            let editable = editable.get();
            rows.into_iter()
                .map(|(id, name, capacity, details, _)| {
                    let staff = text::aid_station_staff_count(details.staff.len());
                    let button = format!("aid-station-details-{}-button", core::slug(&id));
                    view! {
                        <li class="unit-card aid-station-card" data-aid-station=id.clone() data-kind="aid_station" hidden=move || !shown.get()>
                            <div class="card-head">
                                <h3 class="aid-station-card__name"><crate::shell::ui::Icon name="tent" />{name.clone()}</h3>
                                {editable.then({
                                    let id = id.clone();
                                    move || view! {
                                    <crate::shell::ui::EditButton id=button.clone() icon="pencil" word=text::aid_station_details() icon_only=true
                                        label=text::aid_station_details_label(&name)
                                        on_click=Callback::new(move |()| {
                                            draft.fill(&name, capacity, &details);
                                            back.set(button.clone());
                                            editing.set(Some(id.clone()));
                                        }) />
                                }})}
                            </div>
                            <p class="unit-card__details">{text::aid_station_kind()} " · " {text::aid_station_places(capacity)}</p>
                            <p class="aid-station-card__staff">{staff}</p>
                        </li>
                    }
                })
                .collect_view()
        }}
    }
    .into_any();
    let dialogs = view! {
        <crate::shell::ui::EditDialog id="aid-station-details" open=Signal::derive(move || edited.with(Option::is_some))
            on_close=close back
            title=Signal::derive(move || edited.with(|e| e.as_ref().map(|e| text::aid_station_edit_title(&e.1)).unwrap_or_default()))>
            {move || edited.get().map(|(id, name, capacity, details)| {
                crate::shell::views::keep_focus();
                view! { <AidStationDetailsPanel core revision id name capacity details draft patients=held on_done=close /> }
            })}
        </crate::shell::ui::EditDialog>
    }
    .into_any();
    (items, dialogs)
}

/// Sets up a UHS with its name and capacity, which also gives it its places (UHS-1, UHS-7).
#[component]
fn NewAidStationForm(core: Handle, revision: RwSignal<u64>) -> impl IntoView {
    let created = use_context::<crate::shell::ui::CreateOpen>();
    let name = RwSignal::new(String::new());
    let capacity = RwSignal::new("10".to_owned());
    let error = RwSignal::new(None::<String>);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (n, cap) = (
            name.get().trim().to_owned(),
            capacity.get().trim().parse::<u32>(),
        );
        match cap {
            Ok(cap) if !n.is_empty() && cap > 0 => {
                match core::create_aid_station(core, revision, &n, cap) {
                    Ok(()) => {
                        name.set(String::new());
                        error.set(None);
                        crate::shell::ui::CreateOpen::done(created);
                    }
                    Err(e) => error.set(Some(e)),
                }
            }
            _ => error.set(Some(format!("{}: > 0", text::aid_station_capacity()))),
        }
    };
    view! {
        <form on:submit=submit class="form form--inline new-aid-station">
            <div class="field">
                <label for="aid-station-name">{text::aid_station_name()}</label>
                <input id="aid-station-name" type="text" required bind:value=name />
            </div>
            <div class="field field--small">
                <label for="aid-station-capacity">{text::aid_station_capacity()}</label>
                <input id="aid-station-capacity" type="text" inputmode="numeric" pattern="[0-9]+" required bind:value=capacity />
            </div>
            <button type="submit" class="button">{text::aid_station_submit()}</button>
        </form>
        <p role="alert" class="error">{move || error.get()}</p>
    }
}
