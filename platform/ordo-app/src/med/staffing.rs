//! A UHS asks for a physician or a paramedic (UHS-15): its staff ask in *UHS – Patienten*;
//! the incident command sees the request in *Disposition* and in the bell, puts a person on
//! the UHS's staff list (which gives them access to its patients, UHS-10), gives them an
//! Auftrag to go there, and closes it. Only the UHS's staff ask; the server checks it too.

use leptos::prelude::*;
use ordo_med_patients::staffing::{self, Closed, Need, Requested, StaffRequests};
use ordo_med_patients::{self as med, AidStationUpdated};

use crate::core::{self, Handle};
use crate::med::text;

/// The incident's staff requests, computed from the shared events.
pub fn list(core: Handle) -> StaffRequests {
    core.with_value(|c| StaffRequests::from_events(&c.events(staffing::COMPARTMENT)))
}

/// Whether this person is on the staff list of `aid_station`: only they ask for it (UHS-15).
fn on_staff(core: Handle, aid_station: &str) -> bool {
    core.with_value(|c| {
        let me = c.replica.user().to_string();
        med::aid_station_details(&c.events(med::AID_STATION_COMPARTMENT))
            .get(aid_station)
            .is_some_and(|d| d.staff.iter().any(|s| s.trim().eq_ignore_ascii_case(&me)))
    })
}

/// Records a request of `aid_station` for `need`.
fn request(core: Handle, revision: RwSignal<u64>, aid_station: &str, need: Need) {
    let Some(id) = core::new_ulid() else { return };
    let payload = Requested {
        request: id.to_string(),
        aid_station: aid_station.to_owned(),
        need,
    }
    .encode();
    if let Ok(payload) = payload {
        let _ = core::record(
            core,
            revision,
            staffing::kinds::REQUESTED,
            &payload,
            text::staff_requested(&core::aid_station_name(core, aid_station), need),
        );
    }
}

/// Closes a request: met by `person` (put on the staff list first), or withdrawn.
fn close(core: Handle, revision: RwSignal<u64>, request: &str, person: Option<String>) {
    if let Ok(payload) = (Closed {
        request: request.to_owned(),
        person,
    })
    .encode()
    {
        let _ = core::record(
            core,
            revision,
            staffing::kinds::CLOSED,
            &payload,
            text::staff_request_closed().to_owned(),
        );
    }
}

// [impl->dsn~uhs-staff-request~2]
/// In *UHS – Patienten*, for the UHS the person works at: ask for a physician or a
/// paramedic, and see the requests and who comes.
#[component]
pub fn StaffRequestPanel(
    core: Handle,
    revision: RwSignal<u64>,
    aid_station: Signal<String>,
) -> impl IntoView {
    let requests = Memo::new(move |_| {
        revision.track();
        let aid_station = aid_station.get();
        list(core)
            .of_aid_station(&aid_station)
            .into_iter()
            .take(3)
            .map(|r| {
                let state = match &r.closed {
                    None => text::staff_request_open().to_owned(),
                    Some((_, _, Some(p))) => {
                        text::staff_request_met(crate::shell::profile::display_text(core, p))
                    }
                    Some((_, _, None)) => text::staff_request_withdrawn().to_owned(),
                };
                (
                    text::staff_need(r.requested.need),
                    core::moment(r.at.wall_ms),
                    state,
                )
            })
            .collect::<Vec<_>>()
    });
    // Always shown, so people find it; without a chosen UHS, or for someone not on its
    // staff list, the buttons are off and the hint says why (product owner, 2026-11-18).
    let allowed = Memo::new(move |_| {
        revision.track();
        let aid_station = aid_station.get();
        !aid_station.is_empty() && on_staff(core, &aid_station)
    });
    let hint = move || {
        let chosen = aid_station.get();
        if chosen.is_empty() {
            text::staff_request_choose_aid_station().to_owned()
        } else if allowed.get() {
            text::staff_request_for(core::aid_station_name(core, &chosen))
        } else {
            text::staff_request_not_staff(core::aid_station_name(core, &chosen))
        }
    };
    view! {
            <section class="card staff-requests" aria-labelledby="staff-requests-title">
                <h2 id="staff-requests-title">{text::staff_requests_title()}</h2>
                <p class="hint" id="staff-requests-hint">{hint}</p>
                <div class="row">
                    {[Need::Physician, Need::Paramedic].into_iter().map(|need| view! {
                        <button type="button" class="button" disabled=move || !allowed.get() aria-describedby="staff-requests-hint"
                            on:click=move |_| request(core, revision, &aid_station.get_untracked(), need)>
                            {text::staff_request_button(need)}
                        </button>
                    }).collect_view()}
                </div>
                {move || {
                    let list = requests.get();
                    (!list.is_empty()).then(|| view! {
                        <ul class="staff-requests__list">
                            {list.into_iter().map(|(need, at, state)| view! { <li>{need} " · " {at} " · " {state}</li> }).collect_view()}
                        </ul>
                    })
                }}
            </section>
    }
}

// [impl->dsn~uhs-staff-request~2]
/// In *Führung – Disposition*: the open requests of the UHS; the command names a person,
/// who goes on the UHS's staff list and gets an Auftrag to go there, and the request is
/// closed.
#[component]
pub fn StaffRequestsBoard(core: Handle, revision: RwSignal<u64>) -> impl IntoView {
    let open = Memo::new(move |_| {
        revision.track();
        list(core).open().into_iter().cloned().collect::<Vec<_>>()
    });
    let people = Memo::new(move |_| {
        revision.track();
        core::incident_people(core)
    });
    view! {
        <Show when=move || open.with(|o| !o.is_empty())>
            <section class="card staff-board" aria-labelledby="staff-board-title">
                <h2 id="staff-board-title">{text::staff_board_title()}</h2>
                <ul class="report-list">
                    {move || open.get().into_iter().map(|r| {
                        let id = r.requested.request.clone();
                        let aid_station_id = r.requested.aid_station.clone();
                        let aid_station = core::aid_station_name(core, &aid_station_id);
                        let need = r.requested.need;
                        let field = format!("staff-{id}");
                        let person = RwSignal::new(String::new());
                        let label = text::staff_request_label(&aid_station, need);
                        let (send_id, drop_id) = (id.clone(), id.clone());
                        let send = move |ev: leptos::ev::SubmitEvent| {
                            ev.prevent_default();
                            let who = person.get_untracked().trim().to_owned();
                            if who.is_empty() {
                                return;
                            }
                            // On the staff list, kept once; then the request is met.
                            let mut staff = core.with_value(|c| {
                                med::aid_station_details(&c.events(med::AID_STATION_COMPARTMENT))
                                    .remove(&aid_station_id)
                                    .map(|d| d.staff)
                                    .unwrap_or_default()
                            });
                            staff.retain(|s| !ordo_units::same_person(s, &who));
                            staff.push(who.clone());
                            let update = AidStationUpdated { id: aid_station_id.clone(), staff: Some(staff), ..Default::default() };
                            if core::update_aid_station(core, revision, &update).is_ok() {
                                // The person sees where to go (product owner, 2026-11-18).
                                let aid_station = core::aid_station_name(core, &aid_station_id);
                                let task = ordo_tasks::TaskGiven {
                                    person: Some(who.clone()),
                                    place: Some(aid_station.clone()),
                                    text: text::staff_task(&aid_station, need),
                                    ..ordo_tasks::TaskGiven::default()
                                };
                                let _ = core::give_task(core, revision, task);
                                close(core, revision, &send_id, Some(who));
                            }
                        };
                        view! {
                            <li class="report-card" data-request=id.clone()>
                                <p><strong>{label.clone()}</strong> " · " <crate::shell::ui::Moment at=r.at.wall_ms /></p>
                                <form class="form--inline" novalidate on:submit=send>
                                    <div class="field">
                                        <label for=field.clone()>{text::staff_send()}</label>
                                        <input id=field.clone() type="text" autocomplete="off" list=format!("{field}-people") bind:value=person />
                                        <crate::shell::ui::Suggestions id=format!("{field}-people") values=people core />
                                    </div>
                                    <button type="submit" class="button button--small">{text::staff_assign()}</button>
                                    // [impl->dsn~icon-rules~1]
                                    <crate::shell::ui::IconButton icon="x" word=text::staff_withdraw() quiet=true
                                        label=text::staff_withdraw_label(&label)
                                        on_click=Callback::new(move |()| close(core, revision, &drop_id, None)) />
                                </form>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        </Show>
    }
}

// [impl->dsn~uhs-staff-request~2]
/// The Med package's items for the bell (TASK-3): open staff requests, for the incident
/// command, linking to *Disposition* on its tab of the staff requests (ADR-0104).
pub(crate) fn bell(core: Handle) -> Vec<crate::shell::attention::Notice> {
    if !core.with_value(|c| c.may(crate::core::permission::VIEW_SITUATION)) {
        return Vec::new();
    }
    let dispatch = crate::shell::nav::Route::record("command.lead", "dispatch", "staff");
    list(core)
        .open()
        .into_iter()
        .map(|r| {
            crate::shell::attention::Notice::new(
                format!("staff:{}", r.requested.request),
                crate::shell::attention::Severity::Attention,
                text::staff_requested(
                    &crate::core::aid_station_name(core, &r.requested.aid_station),
                    r.requested.need,
                ),
            )
            .to(dispatch.clone())
        })
        .collect()
}
