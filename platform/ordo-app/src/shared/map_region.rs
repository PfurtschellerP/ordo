//! The incident's map region (MAP-8, ADR-0057, ADR-0062, ADR-0121): the incident command
//! adds areas, each a centre and a radius, the server cuts them from the open world map, the
//! page shows the progress and lists the areas, each removable. On the page *Vorbereitung –
//! Einsatz*.

use leptos::prelude::*;
use ordo_sync::message::{MapArea, MapRegion, MapRegionRequest, MapRegionState};

use crate::core::{self, Handle};
use crate::shared::text;

/// Reads a coordinate as typed: a decimal number, with a point or a comma.
fn degrees(value: &str) -> Option<f64> {
    value
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// The incident location on the situation map, if an incident is open and has one.
fn incident_location(core: Handle) -> Option<[f64; 2]> {
    core.with_value(|c| {
        let events = c.events(ordo_map::COMPARTMENT);
        ordo_map::SituationMap::from_events(&events)
            .objects
            .get(ordo_map::INCIDENT_OBJECT)
            .and_then(|o| o.placed.geometry.anchor())
    })
}

fn state_line(region: &MapRegion) -> String {
    match region.state {
        MapRegionState::None => text::map_region_none().to_owned(),
        MapRegionState::Running => {
            text::map_region_running(region.done.unwrap_or(0), region.total.unwrap_or(0))
        }
        MapRegionState::Ready => text::map_region_ready(
            region.areas.len(),
            region.bytes.unwrap_or(0) as f64,
            region.at.map(core::date_time),
        ),
        MapRegionState::Failed => {
            text::map_region_failed(region.error.as_deref().unwrap_or_default())
        }
    }
}

/// An area's name: the place chosen when it was cut, else its centre.
fn area_name(area: &MapArea) -> String {
    area.label.clone().unwrap_or_else(|| {
        format!(
            "{:.5}, {:.5}",
            f64::from(area.area.lat_e7) / 1e7,
            f64::from(area.area.lon_e7) / 1e7
        )
    })
}

// [impl->dsn~map-region~3]
/// The section: the incident's region, its areas, and a new area cut around a centre.
#[component]
pub fn MapRegionView(core: Handle, revision: RwSignal<u64>) -> impl IntoView {
    let region = Memo::new(move |_| {
        revision.track();
        core.with_value(|c| c.map_region.clone())
    });
    // Ask now, and again until the server answers (a question sent before the connection
    // is open goes nowhere) and while it cuts.
    core::get_map_region(core);
    let alive = StoredValue::new(true);
    on_cleanup(move || alive.set_value(false));
    leptos::task::spawn_local(async move {
        loop {
            core::sleep_ms(1_500).await;
            if !alive.try_get_value().unwrap_or(false) {
                return;
            }
            if region
                .get_untracked()
                .is_none_or(|r| r.state == MapRegionState::Running)
            {
                core::get_map_region(core);
            }
        }
    });
    let start = incident_location(core);
    let lat = RwSignal::new(
        start
            .map(|[_, lat]| format!("{lat:.5}"))
            .unwrap_or_default(),
    );
    let lon = RwSignal::new(
        start
            .map(|[lon, _]| format!("{lon:.5}"))
            .unwrap_or_default(),
    );
    let radius = RwSignal::new("10".to_owned());
    // The place chosen in the address search, as its centre was written into the fields: its
    // name goes with the area unless the centre was changed since.
    let place = RwSignal::new(None::<(String, String, String)>);
    let error = RwSignal::new(None::<&'static str>);
    // [impl->dsn~building-blocks~1]
    // "+ Kartengrundlage" at the card's head, the form in the dialog (ADR-0102).
    let adding = RwSignal::new(false);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (Some(la), Some(lo), Some(r)) = (
            degrees(&lat.get_untracked()),
            degrees(&lon.get_untracked()),
            degrees(&radius.get_untracked()),
        ) else {
            error.set(Some(text::map_region_invalid()));
            return;
        };
        if !(-85.0..=85.0).contains(&la)
            || !(-180.0..=180.0).contains(&lo)
            || !(1.0..=50.0).contains(&r)
        {
            error.set(Some(text::map_region_invalid()));
            return;
        }
        error.set(None);
        adding.set(false);
        let label = place.get_untracked().and_then(|(la, lo, name)| {
            (lat.with_untracked(|l| l.trim() == la) && lon.with_untracked(|l| l.trim() == lo))
                .then_some(name)
        });
        core::cut_map_region(
            core,
            MapRegionRequest {
                lat_e7: (la * 1e7).round() as i32,
                lon_e7: (lo * 1e7).round() as i32,
                radius_m: (r * 1000.0).round() as u32,
            },
            label,
        );
    };
    let running = move || {
        region
            .get()
            .is_some_and(|r| r.state == MapRegionState::Running)
    };
    view! {
        <section class="card map-region" aria-labelledby="map-region-title">
            <div class="section-head">
                <h2 id="map-region-title" class="section-head__title">{text::map_region_title()}</h2>
                <div class="section-head__action">
                    <crate::shell::ui::CreateButton id="region-new" word=text::map_area_word() title=text::map_region_new() open=adding>
                        <div class="edit-dialog__part">
            <p class="hint">{text::map_region_hint()}</p>
            // [impl->dsn~address-search~1]
            <crate::shell::address::AddressSearch core revision id="region"
                on_choose=Callback::new(move |([lo, la], name): crate::shell::address::Chosen| {
                    let (la, lo) = (format!("{la:.5}"), format!("{lo:.5}"));
                    lat.set(la.clone());
                    lon.set(lo.clone());
                    place.set(Some((la, lo, name)));
                }) />
            <form class="form" novalidate on:submit=submit>
                <div class="form--inline">
                    <div class="field">
                        <label for="region-lat">{text::map_region_lat()}</label>
                        <input id="region-lat" type="text" inputmode="decimal" autocomplete="off" bind:value=lat />
                    </div>
                    <div class="field">
                        <label for="region-lon">{text::map_region_lon()}</label>
                        <input id="region-lon" type="text" inputmode="decimal" autocomplete="off" bind:value=lon />
                    </div>
                    <div class="field">
                        <label for="region-radius">{text::map_region_radius()}</label>
                        <input id="region-radius" type="number" min="1" max="50" step="1" bind:value=radius />
                    </div>
                </div>
                <p class="hint">{if start.is_some() { text::map_region_from_incident() } else { text::map_region_coordinates() }}</p>
                <p role="alert" class="error">{move || error.get()}</p>
                <div class="row">
                    <button type="submit" class="button button--primary" disabled=running>{text::map_region_cut()}</button>
                </div>
            </form>
                        </div>
                    </crate::shell::ui::CreateButton>
                </div>
            </div>
            <p class="map-region__state" role="status">
                {move || region.get().map_or_else(|| text::map_loading().to_owned(), |r| state_line(&r))}
            </p>
            {move || {
                region.get().filter(|r| r.state == MapRegionState::Running).map(|r| {
                    let (done, total) = (r.done.unwrap_or(0), r.total.unwrap_or(0).max(1));
                    view! {
                        <progress class="map-region__progress" max=total value=done aria-label=text::map_region_progress()></progress>
                    }
                })
            }}
            <MapAreas core region />
        </section>
    }
}

// [impl->dsn~map-region~3]
/// The areas of the region, newest first (ADR-0121): each with its place, radius, size and
/// time, and its removal behind "⋯", asked once more.
#[component]
fn MapAreas(core: Handle, region: Memo<Option<MapRegion>>) -> impl IntoView {
    let areas = Memo::new(move |_| {
        region.with(|r| r.as_ref().map(|r| r.areas.clone()).unwrap_or_default())
    });
    // The area being asked about: its ID and name.
    let asking = RwSignal::new(None::<(String, String)>);
    view! {
        <Show when=move || areas.with(|a| !a.is_empty())>
            <ul class="item-rows map-areas" aria-label=text::map_areas()>
                <For each=move || areas.get() key=|a| a.id.clone() let:area>
                    {
                        let name = area_name(&area);
                        let id = area.id.clone();
                        let remove = {
                            let (id, name) = (id.clone(), name.clone());
                            Callback::new(move |()| asking.set(Some((id.clone(), name.clone()))))
                        };
                        let actions = vec![crate::shell::ui::Action {
                            text: text::map_area_remove(),
                            label: text::map_area_remove_label(&name),
                            quiet: true,
                            run: remove,
                        }];
                        view! {
                            <crate::shell::ui::ItemRow class="map-area"
                                actions=view! {
                                    <crate::shell::ui::MoreActions id=format!("map-area-{}", core::slug(&id))
                                        label=text::map_area_more(&name) actions menu_only=true />
                                }.into_any()>
                                <span class="map-area__name">{name.clone()}</span>
                                <span class="map-area__detail hint">{text::map_area(
                                    f64::from(area.area.radius_m) / 1000.0,
                                    area.bytes as f64,
                                    core::moment(area.at),
                                )}</span>
                            </crate::shell::ui::ItemRow>
                        }
                    }
                </For>
            </ul>
        </Show>
        {move || asking.get().map(|(id, name)| view! {
            <div class="map-areas__ask">
                <p role="alert">{text::map_area_remove_question(&name)}</p>
                <div class="actions">
                    <button type="button" class="button button--small button--danger" on:click=move |_| {
                        core::remove_map_area(core, &id);
                        asking.set(None);
                    }>{text::map_area_remove_confirm()}</button>
                    <button type="button" class="button button--small button--quiet" on:click=move |_| asking.set(None)>{text::cancel()}</button>
                </div>
            </div>
        })}
    }
}
