//! The situation map (MAP-1, MAP-2, ADR-0006): the view *Lagekarte* with the map, the list
//! of everything on it (A11Y-5) and the offline copy of the map region, objects shown with
//! the profile's tactical symbols (MAP-3); and the editor page *Karte bearbeiten*
//! (ADR-0064), where the incident command places, moves, draws and reshapes. The map itself
//! is MapLibre GL JS behind ORDO's glue `map/ordo-map.js`, imported only when a map opens.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use base64::Engine as _;
use leptos::prelude::*;
use ordo_map::{
    Geometry, ObjectKind, ObjectPlaced, ObjectRemoved, SituationMap, Symbol, SymbolCatalogue,
};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

use crate::core::{self, Handle};
use crate::shared::text;
use crate::shell::nav::Route;
use crate::shell::ui::Icon;

/// Where the glue is served (copied by Trunk, cached by the service worker).
const GLUE: &str = "/map/ordo-map.js";

// A module snippet, not `new Function`: the Content Security Policy forbids eval.
#[wasm_bindgen::prelude::wasm_bindgen(
    inline_js = "export function import_module(path) { return import(path); }"
)]
extern "C" {
    fn import_module(path: &str) -> js_sys::Promise;
}

/// Imports the glue module (a dynamic `import()`, so the map code loads only here).
async fn glue() -> Result<JsValue, JsValue> {
    JsFuture::from(import_module(GLUE)).await
}

/// Calls an exported function of the glue.
fn call(module: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let f: js_sys::Function = js_sys::Reflect::get(module, &JsValue::from_str(name))?.dyn_into()?;
    f.apply(&JsValue::NULL, &args.iter().collect::<js_sys::Array>())
}

/// Calls an async export of the glue and waits for it.
async fn call_async(module: &JsValue, name: &str, args: &[JsValue]) -> Result<JsValue, JsValue> {
    let promise: js_sys::Promise = call(module, name, args)?.dyn_into()?;
    JsFuture::from(promise).await
}

/// The profile's tactical symbols (`symbols/symbols.json`, checked at build time).
static SYMBOLS: LazyLock<SymbolCatalogue> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/symbols.json")))
        .expect("symbols were checked at build time")
});

/// What can be drawn (`map/drawings.toml`, checked at build time; MAP-4).
static DRAWINGS: LazyLock<ordo_map::DrawingCatalogue> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/drawings.json")))
        .expect("drawing categories were checked at build time")
});

/// The symbols' SVG files by symbol ID, as JSON for the glue.
const SYMBOL_IMAGES: &str = include_str!(concat!(env!("OUT_DIR"), "/symbol-images.json"));

/// A symbol as a `data:` URL for an `<img>`.
fn symbol_url(id: &str) -> Option<String> {
    static IMAGES: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
        serde_json::from_str(SYMBOL_IMAGES).expect("symbols were checked at build time")
    });
    IMAGES.get(id).map(|svg| {
        format!(
            "data:image/svg+xml;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(svg)
        )
    })
}

// [impl->dsn~org-chart~5]
/// A position kind's tactical sign in one colour, as a `data:` URL for a CSS mask over the
/// text colour (ADR-0110); none where the profile has no sign for the kind.
pub fn position_sign(kind: &str) -> Option<String> {
    static IMAGES: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
        serde_json::from_str(SYMBOL_IMAGES).expect("symbols were checked at build time")
    });
    let symbol = SYMBOLS.for_position(kind)?;
    IMAGES.get(&symbol.id).map(|svg| {
        format!(
            "url(\"data:image/svg+xml;base64,{}\")",
            base64::engine::general_purpose::STANDARD.encode(ordo_map::symbols::one_colour(svg))
        )
    })
}

// [impl->dsn~tactical-symbols~2]
/// Which symbol each object gets (MAP-3), by object ID: a unit by its type or service, a
/// UHS by its kind, a position by its kind, the incident location its own. Objects this
/// device cannot look up (e.g. a UHS without access to medical data) get none.
fn symbols_of(core: Handle, map: &SituationMap) -> BTreeMap<String, Symbol> {
    let units = core
        .with_value(|c| ordo_units::UnitRegister::from_events(&c.events(ordo_units::COMPARTMENT)));
    let aid_station = crate::med::aid_station::aid_station_list(core);
    let structure = crate::shared::command::structure(core);
    let tasks = crate::shared::tasks::task_list(core);
    map.objects
        .values()
        .filter_map(|o| {
            let reference = o.placed.reference.as_deref().unwrap_or_default();
            let symbol = match o.placed.kind {
                ObjectKind::Incident => SYMBOLS.for_incident(),
                ObjectKind::Unit => units
                    .units
                    .get(reference)
                    .and_then(|u| SYMBOLS.for_unit(&u.unit_type, u.service.as_deref())),
                ObjectKind::AidStation => aid_station
                    .iter()
                    .find(|u| u.id == reference)
                    .and_then(|u| serde_json::to_value(u.kind).ok())
                    .and_then(|kind| kind.as_str().and_then(|k| SYMBOLS.for_aid_station(k))),
                ObjectKind::Position => structure
                    .positions
                    .get(reference)
                    .and_then(|p| SYMBOLS.for_position(&p.created.kind)),
                ObjectKind::Task => tasks
                    .tasks
                    .get(reference)
                    .and_then(|t| t.given.kind)
                    .and_then(|k| SYMBOLS.for_report(k.id())),
                ObjectKind::Symbol => SYMBOLS.symbol(reference),
                ObjectKind::Drawing => None,
            }?;
            Some((o.placed.object.clone(), symbol.clone()))
        })
        .collect()
}

/// The objects as a GeoJSON FeatureCollection (RFC 7946) for the glue; `symbol` names the
/// image the glue shows for a point.
fn geojson(map: &SituationMap, symbols: &BTreeMap<String, Symbol>) -> String {
    let features: Vec<serde_json::Value> = map
        .objects
        .values()
        .map(|o| {
            // `object` lets a tap find the object (MapLibre keeps only numeric feature IDs).
            let mut properties = serde_json::json!({
                "label": o.placed.label,
                "kind": o.placed.kind,
                "object": o.placed.object,
            });
            if let Some(symbol) = symbols.get(&o.placed.object) {
                properties["symbol"] = serde_json::Value::from(symbol.id.clone());
            }
            // A drawing's line pattern, from its category (MAP-4).
            if let Some(category) = o.placed.reference.as_deref().and_then(|r| DRAWINGS.get(r))
                && o.placed.kind == ObjectKind::Drawing
            {
                properties["line"] = serde_json::to_value(category.line).unwrap_or_default();
            }
            serde_json::json!({
                "type": "Feature",
                "id": o.placed.object,
                "properties": properties,
                "geometry": o.placed.geometry,
            })
        })
        .collect();
    serde_json::json!({ "type": "FeatureCollection", "features": features }).to_string()
}

/// "48.37012, 10.89123" (latitude first, as people read coordinates).
fn coordinates(g: &Geometry) -> String {
    g.anchor()
        .map_or_else(String::new, |[lon, lat]| format!("{lat:.5}, {lon:.5}"))
}

/// What the map shows and where it comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum MapState {
    Loading,
    Ready(&'static str),
    Unavailable,
}

/// The glue module and the map handle, once created (JS values stay on this thread).
type MapHandle = StoredValue<Option<(JsValue, JsValue)>, LocalStorage>;

/// Calls the glue's `name` with the map handle and `args`, if the map is there.
fn with_map(handle: MapHandle, name: &str, args: &[JsValue]) -> Option<JsValue> {
    handle
        .try_with_value(|h| {
            let (module, map) = h.as_ref()?;
            let mut all = vec![map.clone()];
            all.extend_from_slice(args);
            call(module, name, &all).ok()
        })
        .flatten()
}

/// The map's centre: longitude, latitude.
fn map_centre(handle: MapHandle) -> Option<[f64; 2]> {
    let c: js_sys::Array = with_map(handle, "centre", &[])?.dyn_into().ok()?;
    Some([c.get(0).as_f64()?, c.get(1).as_f64()?])
}

/// Moves the map to a point.
fn show_at(handle: MapHandle, at: [f64; 2]) {
    let _ = with_map(
        handle,
        "flyTo",
        &[JsValue::from_f64(at[0]), JsValue::from_f64(at[1])],
    );
}

/// The incident's map objects, their symbols, and whether this person may edit them.
#[derive(Clone, Copy)]
struct Situation {
    map: Memo<SituationMap>,
    symbols: Memo<BTreeMap<String, Symbol>>,
    editable: Memo<bool>,
    /// The ticket to read the map region and when a region was last cut: a map made
    /// without the region looks again when either changes (MAP-8).
    region: Memo<(Option<String>, Option<u64>)>,
}

fn situation(core: Handle, revision: RwSignal<u64>) -> Situation {
    let editable = core::permitted(core, revision, core::permission::EDIT_UNITS);
    let map = Memo::new(move |_| {
        revision.track();
        let map = core.with_value(|c| SituationMap::from_events(&c.events(ordo_map::COMPARTMENT)));
        crate::shared::tasks::needed_pins(core, map)
    });
    let symbols = Memo::new(move |_| {
        revision.track();
        map.with(|s| symbols_of(core, s))
    });
    let region = Memo::new(move |_| {
        revision.track();
        core.with_value(|c| {
            let cut = c
                .map_region
                .as_ref()
                .filter(|r| r.state == ordo_sync::message::MapRegionState::Ready)
                .and_then(|r| r.at);
            (c.map_ticket.clone(), cut)
        })
    });
    Situation {
        map,
        symbols,
        editable,
        region,
    }
}

/// The map's state line for where its region comes from, as the glue names it.
fn region_from(from: &str) -> &'static str {
    match from {
        "device" => text::map_from_device(),
        "server" => text::map_from_server(),
        _ => text::map_no_region(),
    }
}

// [impl->dsn~situation-map~5]
/// Creates the map in `node` once it is in the page, keeps it showing the objects, and
/// removes it with the view. A `cooperative` map, within a page, moves with two fingers
/// (or Ctrl and the wheel) and says so; one finger and the wheel scroll the page.
fn mount_map(
    core: Handle,
    node: NodeRef<leptos::html::Div>,
    s: Situation,
    cooperative: bool,
) -> (MapHandle, RwSignal<MapState>) {
    let features = move || s.map.with(|m| s.symbols.with(|y| geojson(m, y)));
    let state = RwSignal::new(MapState::Loading);
    let handle: MapHandle = StoredValue::new_local(None);
    Effect::new(move || {
        let Some(element) = node.get() else { return };
        if handle.with_value(Option::is_some) {
            return;
        }
        let centre = s.map.with_untracked(SituationMap::centre);
        leptos::task::spawn_local(async move {
            let created = async {
                let module = glue().await?;
                let centre = centre.map_or(JsValue::NULL, |[lon, lat]| {
                    js_sys::Array::of2(&JsValue::from_f64(lon), &JsValue::from_f64(lat)).into()
                });
                // [impl->dsn~map-region~2]
                // The incident's region, read with this connection's ticket (ADR-0062),
                // which follows the welcome: wait for it briefly while connecting.
                for _ in 0..30 {
                    let offline = core.with_value(|c| c.connection == core::Connection::Offline);
                    if offline || core::map_ticket(core).is_some() {
                        break;
                    }
                    core::sleep_ms(100).await;
                }
                let (incident, ticket) = region_args(core);
                let hints = if cooperative {
                    let hints = js_sys::Object::new();
                    for (key, hint) in [
                        (
                            "CooperativeGesturesHandler.MobileHelpText",
                            text::map_hint_touch(),
                        ),
                        (
                            "CooperativeGesturesHandler.WindowsHelpText",
                            text::map_hint_wheel(),
                        ),
                        (
                            "CooperativeGesturesHandler.MacHelpText",
                            text::map_hint_wheel_mac(),
                        ),
                    ] {
                        js_sys::Reflect::set(&hints, &key.into(), &hint.into())?;
                    }
                    hints.into()
                } else {
                    JsValue::NULL
                };
                let map = call_async(
                    &module,
                    "create",
                    &[
                        element.into(),
                        centre,
                        JsValue::from_str(text::map_label()),
                        incident,
                        ticket,
                        hints,
                    ],
                )
                .await?;
                // The symbols first, so the objects find their images.
                call_async(
                    &module,
                    "setSymbols",
                    &[map.clone(), JsValue::from_str(SYMBOL_IMAGES)],
                )
                .await?;
                Ok::<_, JsValue>((module, map))
            };
            match created.await {
                Ok((module, map)) => {
                    let from = call(&module, "regionSource", std::slice::from_ref(&map))
                        .ok()
                        .and_then(|v| v.as_string())
                        .unwrap_or_default();
                    // The view may have closed meanwhile: then the map goes too.
                    let Some(json) = s.map.try_with_untracked(|_| untrack(features)) else {
                        let _ = call(&module, "destroy", &[map]);
                        return;
                    };
                    let _ = call(
                        &module,
                        "setObjects",
                        &[map.clone(), JsValue::from_str(&json)],
                    );
                    if let Some((module, map)) = handle.try_set_value(Some((module, map))).flatten()
                    {
                        let _ = call(&module, "destroy", &[map]);
                        return;
                    }
                    state.set(MapState::Ready(region_from(&from)));
                }
                Err(e) => {
                    web_sys::console::warn_1(&format!("ORDO map: {e:?}").into());
                    let _ = state.try_set(MapState::Unavailable);
                }
            }
        });
    });
    // Every change of the objects goes to the map.
    Effect::new(move || {
        let json = features();
        let _ = with_map(handle, "setObjects", &[JsValue::from_str(&json)]);
    });
    // [impl->dsn~map-region~2]
    // A map made before the region was cut, or before its ticket came (a slow start), takes
    // the region when it is there, without a reload.
    Effect::new(move || {
        // Read, not only tracked: a memo never read is never computed, so it would never
        // follow the connection.
        let _ = s.region.get();
        if state.get() != MapState::Ready(text::map_no_region()) {
            return;
        }
        let Some((module, map)) = handle.try_with_value(Clone::clone).flatten() else {
            return;
        };
        let (incident, ticket) = region_args(core);
        leptos::task::spawn_local(async move {
            if let Ok(from) = call_async(&module, "useRegion", &[map, incident, ticket]).await
                && let Some(from) = from.as_string()
                && from != "none"
            {
                let _ = state.try_set(MapState::Ready(region_from(&from)));
            }
        });
    });
    on_cleanup(move || {
        let _ = with_map(handle, "destroy", &[]);
    });
    (handle, state)
}

/// The line under the title: loading, where the map region comes from, or no map.
#[component]
fn MapStateLine(state: RwSignal<MapState>) -> impl IntoView {
    view! {
        <p class="situation__state" role="status">
            {move || match state.get() {
                MapState::Loading => text::map_loading(),
                MapState::Ready(from) => from,
                MapState::Unavailable => text::map_unavailable(),
            }}
        </p>
    }
}

/// The map's frame; the crosshair marks the centre where the keyboard places and draws.
#[component]
fn MapFrame(
    node: NodeRef<leptos::html::Div>,
    state: RwSignal<MapState>,
    #[prop(default = false)] crosshair: bool,
) -> impl IntoView {
    view! {
        <div class="situation__frame">
            <div class="situation__map" node_ref=node data-map=move || match state.get() {
                MapState::Ready(_) => "ready",
                MapState::Loading => "loading",
                MapState::Unavailable => "unavailable",
            }></div>
            {crosshair.then(|| view! { <div class="situation__crosshair" aria-hidden="true"></div> })}
        </div>
    }
}

// [impl->dsn~situation-map~5]
/// The device's own position, only when asked: the map moves there.
#[component]
fn LocateButton(handle: MapHandle, state: RwSignal<MapState>) -> impl IntoView {
    let located = RwSignal::new(None::<&'static str>);
    let locate = move |_| {
        let Some((module, map)) = handle.with_value(Clone::clone) else {
            return;
        };
        located.set(Some(text::map_locating()));
        leptos::task::spawn_local(async move {
            let result = call_async(&module, "locate", &[map]).await;
            let _ = located.try_set(Some(match result {
                Ok(_) => text::map_located(),
                Err(e) if e.as_string().as_deref() == Some("denied") => text::map_locate_denied(),
                Err(_) => text::map_locate_failed(),
            }));
        });
    };
    view! {
        <button id="map-locate" type="button" class="button button--small"
            disabled=move || !matches!(state.get(), MapState::Ready(_))
            on:click=locate>{text::map_locate()}</button>
        <p role="status" class="hint map-locate__state">{move || located.get()}</p>
    }
}

/// What an object is, as the list says it: a drawing by its category.
fn kind_label(placed: &ObjectPlaced) -> String {
    match (
        placed.kind,
        placed.reference.as_deref().and_then(|r| DRAWINGS.get(r)),
    ) {
        (ObjectKind::Drawing, Some(c)) => c.label.clone(),
        // A symbol of its own says which one (MAP-10).
        (ObjectKind::Symbol, _) => placed
            .reference
            .as_deref()
            .and_then(|r| SYMBOLS.symbol(r))
            .map_or_else(
                || text::map_kind(ObjectKind::Symbol).to_owned(),
                |s| s.label.clone(),
            ),
        (kind, _) => text::map_kind(kind).to_owned(),
    }
}

/// The list of everything on the map (A11Y-5). Each row shows the object on the map and,
/// with `cards`, opens its card (MAP-11); on the editor page each object can be chosen
/// (`edit`) and removed, and a removal can be undone. Repeated row actions are icon buttons
/// with the object in their name (the icon rules).
#[component]
fn ObjectList(
    core: Handle,
    revision: RwSignal<u64>,
    s: Situation,
    handle: MapHandle,
    #[prop(default = None)] edit: Option<Callback<String>>,
    #[prop(optional)] cards: bool,
) -> impl IntoView {
    // The object whose card is open in the list.
    let open = RwSignal::new(None::<String>);
    view! {
        <h3 id="objects-title">{text::map_objects()}</h3>
        {move || {
            let list: Vec<_> = s.map.with(|m| m.list().into_iter().cloned().collect());
            let symbols = s.symbols.get();
            if list.is_empty() {
                return view! { <p class="hint">{text::map_objects_none()}</p> }.into_any();
            }
            let editing = edit.is_some() && s.editable.get();
            view! {
                <ul class="map-objects" aria-labelledby="objects-title" data-keys="list">
                    {list
                        .into_iter()
                        .map(|o| {
                            let label = o.placed.label.clone();
                            let object = o.placed.object.clone();
                            let show = o.placed.geometry.anchor().map(|at| view! {
                                <crate::shell::ui::IconButton icon="map-pin" word=text::map_show()
                                    label=text::map_show_label(&label)
                                    on_click=Callback::new(move |()| show_at(handle, at)) />
                            });
                            let details = cards.then(|| {
                                let object = object.clone();
                                let is_open = Signal::derive({
                                    let object = object.clone();
                                    move || open.with(|o| o.as_deref() == Some(object.as_str()))
                                });
                                view! {
                                    <crate::shell::ui::IconButton icon="info" word=text::map_details()
                                        label=text::map_details_label(&label) expanded=is_open
                                        on_click=Callback::new(move |()| open.update(|o| {
                                            *o = (o.as_deref() != Some(object.as_str())).then(|| object.clone());
                                        })) />
                                }
                            });
                            let tools = editing.then(|| {
                                let edit = edit.expect("editing has a callback");
                                let (chosen, gone) = (object.clone(), o.placed.clone());
                                view! {
                                    <crate::shell::ui::IconButton icon="pencil" word=text::map_edit_object()
                                        label=text::map_edit_label(&label)
                                        on_click=Callback::new(move |()| edit.run(chosen.clone())) />
                                    <crate::shell::ui::IconButton icon="trash-2" word=text::map_remove() quiet=true
                                        label=text::map_remove_label(&label)
                                        on_click=Callback::new(move |()| {
                                            remove(core, revision, &gone.object);
                                            // [impl->dsn~icon-rules~1]
                                            let placed = gone.clone();
                                            crate::shell::ui::offer_undo(text::map_removed(&placed.label), move || {
                                                place(core, revision, &placed);
                                            });
                                        }) />
                                }
                            });
                            let card = cards.then(|| {
                                let object = object.clone();
                                move || open.with(|o| o.as_deref() == Some(object.as_str())).then(|| view! {
                                    <crate::shared::object_card::ObjectCard core revision object=object.clone()
                                        on_close=Callback::new(move |()| open.set(None)) />
                                })
                            });
                            // The symbol's name as its text, e.g. "Rettungswagen".
                            let symbol = symbols.get(&o.placed.object).and_then(|s| {
                                symbol_url(&s.id).map(|url| view! {
                                    <img class="map-object__symbol" src=url alt=s.label.clone() data-symbol=s.id.clone() />
                                })
                            });
                            view! {
                                <li class="map-object" data-object=object.clone()>
                                    <div class="map-object__row">
                                        {symbol}
                                        <span class="map-object__name">
                                            <strong>{label.clone()}</strong> " · "
                                            {kind_label(&o.placed)}
                                            " · " <span class="map-object__at">{coordinates(&o.placed.geometry)}</span>
                                        </span>
                                        <div class="map-object__actions">{show}{details}{tools}</div>
                                    </div>
                                    {card}
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            }
            .into_any()
        }}
    }
}

/// Writes a placement; `false` if it is not valid or not stored.
fn place(core: Handle, revision: RwSignal<u64>, placed: &ObjectPlaced) -> bool {
    placed.check().is_ok()
        && core::map_event(
            core,
            revision,
            ordo_map::kinds::PLACED,
            &placed.encode().unwrap_or_default(),
        )
        .is_ok()
}

/// Takes an object off the map.
fn remove(core: Handle, revision: RwSignal<u64>, object: &str) {
    let removed = ObjectRemoved {
        object: object.to_owned(),
    };
    let _ = core::map_event(
        core,
        revision,
        ordo_map::kinds::REMOVED,
        &removed.encode().unwrap_or_default(),
    );
}

// [impl->dsn~situation-map~5]
/// *Führung – Lagekarte*: the map with ORDO's objects, the list of them and the offline
/// copy. Editing happens in *Vorbereitung* (ADR-0065).
#[component]
pub fn SituationView(core: Handle, revision: RwSignal<u64>) -> impl IntoView {
    let s = situation(core, revision);
    let node = NodeRef::<leptos::html::Div>::new();
    let (handle, state) = mount_map(core, node, s, false);
    // [impl->dsn~map-object-cards~4]
    // A tap or click on an object opens its card at the object; a tap on the empty map
    // closes it. A mouse resting on an object shows the card too, while the pointer is on
    // the object or on the card (WCAG 1.4.13: it can be moved onto, Escape closes it).
    let chosen = RwSignal::new(None::<String>);
    let hovered = RwSignal::new(None::<String>);
    let on_card = StoredValue::new(false);
    let generation = StoredValue::new(0u64);
    // Hides the pointed-at card shortly after the pointer left, unless it went onto it.
    let leave = move || {
        let mine = generation.get_value() + 1;
        generation.set_value(mine);
        set_timeout(
            move || {
                if generation.try_get_value() == Some(mine)
                    && on_card.try_get_value() == Some(false)
                {
                    let _ = hovered.try_set(None);
                }
            },
            std::time::Duration::from_millis(300),
        );
    };
    let listening = StoredValue::new(false);
    Effect::new(move || {
        if !matches!(state.get(), MapState::Ready(_)) || listening.get_value() {
            return;
        }
        let on_tap = wasm_bindgen::closure::Closure::<dyn FnMut(f64, f64, JsValue, bool)>::new(
            move |_: f64, _: f64, hit: JsValue, _: bool| {
                hovered.set(None);
                chosen.set(hit.as_string());
            },
        );
        let _ = with_map(handle, "onTap", &[on_tap.into_js_value()]);
        // [impl->dsn~map-object-cards~4]
        // Pointing opens the card of forces only, units and UHS, whose cards hold what is
        // not on the map (feedback of 2026-11-19); a click or a tap opens any object's.
        let force = move |id: &str| {
            s.map.with(|m| {
                m.objects.get(id).is_some_and(|o| {
                    matches!(o.placed.kind, ObjectKind::Unit | ObjectKind::AidStation)
                })
            })
        };
        let on_hover = wasm_bindgen::closure::Closure::<dyn FnMut(JsValue)>::new(
            move |hit: JsValue| match hit.as_string().filter(|id| force(id)) {
                Some(object) => {
                    generation.update_value(|g| *g += 1);
                    hovered.set(Some(object));
                }
                None => leave(),
            },
        );
        let _ = with_map(handle, "onHover", &[on_hover.into_js_value()]);
        listening.set_value(true);
    });
    // A clicked card stays; a pointed-at one shows while nothing is clicked.
    let shown = Memo::new(move |_| chosen.get().or_else(|| hovered.get()));
    let close = Callback::new(move |()| {
        chosen.set(None);
        hovered.set(None);
    });
    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && shown.with_untracked(Option::is_some) {
            close.run(());
        }
    });
    on_cleanup(move || keys.remove());
    let anchor = move |id: &str| {
        s.map
            .with(|m| m.objects.get(id).and_then(|o| o.placed.geometry.anchor()))
    };
    // [impl->dsn~command-lage~1]
    // *Auf der Karte* in the lists of *Lage*: once the map shows, it centres on the object
    // and opens its card, and comes into view.
    let frame = NodeRef::<leptos::html::Section>::new();
    if let Some(asks) = use_context::<MapAsks>() {
        Effect::new(move |seen: Option<Option<u32>>| {
            let current = asks.0.get();
            let number = current.as_ref().map(|(n, _)| *n);
            // Not on the first run: only an ask made while the page is open.
            if seen.is_none() || number == seen.flatten() {
                return number;
            }
            if let Some((_, MapAsk::Show(id))) = current {
                request_animation_frame(move || {
                    if let Some(at) = anchor(&id) {
                        show_at(handle, at);
                    }
                    hovered.set(None);
                    chosen.set(Some(id));
                    if let Some(el) = frame.get_untracked() {
                        let options = web_sys::ScrollIntoViewOptions::new();
                        options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                        el.scroll_into_view_with_scroll_into_view_options(&options);
                    }
                });
            }
            number
        });
    }
    // A ring marks the object whose card shows.
    Effect::new(move || {
        let ready = matches!(state.get(), MapState::Ready(_));
        let at = shown.get().and_then(|id| anchor(&id));
        if ready {
            let features: Vec<serde_json::Value> = at
                .map(|p| serde_json::json!({ "type": "Feature", "properties": { "chosen": true }, "geometry": Geometry::Point(p) }))
                .into_iter()
                .collect();
            let json = serde_json::json!({ "type": "FeatureCollection", "features": features });
            let _ = with_map(handle, "setDraft", &[JsValue::from_str(&json.to_string())]);
        }
    });
    // The card stays at its object while the map moves.
    let card = NodeRef::<leptos::html::Div>::new();
    Effect::new(move || {
        let ready = matches!(state.get(), MapState::Ready(_));
        let at = shown.get().and_then(|id| anchor(&id));
        match (ready, at, card.get()) {
            (true, Some([lng, lat]), Some(element)) => {
                let _ = with_map(
                    handle,
                    "pinCard",
                    &[
                        element.into(),
                        JsValue::from_f64(lng),
                        JsValue::from_f64(lat),
                    ],
                );
            }
            _ => {
                let _ = with_map(handle, "unpinCard", &[]);
            }
        }
    });
    view! {
        <section class="card situation" aria-labelledby="situation-title" node_ref=frame>
            <h2 id="situation-title">{text::map_title()}</h2>
            <MapStateLine state />
            <div class="situation__stage">
                <MapFrame node state />
                {move || shown.get().map(|object| view! {
                    <div class="situation__card" node_ref=card data-side="sheet"
                        on:mouseenter=move |_| {
                            on_card.set_value(true);
                            generation.update_value(|g| *g += 1);
                        }
                        on:mouseleave=move |_| {
                            on_card.set_value(false);
                            if chosen.get_untracked().is_none() {
                                leave();
                            }
                        }
                        on:click=move |_| if chosen.get_untracked().is_none() {
                            // Clicked into: it stays until closed.
                            chosen.set(hovered.get_untracked());
                        }>
                        <crate::shared::object_card::ObjectCard core revision object on_close=close />
                    </div>
                })}
            </div>
            <div class="row">
                <LocateButton handle state />
            </div>
            <ObjectList core revision s handle cards=true />
            <OfflineRegion core state handle />
        </section>
    }
}

// [impl->dsn~reports~5]
/// A small map of the incident, centred on one object: an Auftrag's pin for the crew sent
/// there (REP-4), or for the incident command on its card. It moves with two fingers, so
/// one finger scrolls the page.
#[component]
pub fn PlaceMap(
    core: Handle,
    revision: RwSignal<u64>,
    object: String,
    /// "Meinen Standort zeigen", for the crew on its way.
    #[prop(default = true)]
    locate: bool,
) -> impl IntoView {
    let s = situation(core, revision);
    let node = NodeRef::<leptos::html::Div>::new();
    let (handle, state) = mount_map(core, node, s, true);
    let pin = s.map.with_untracked(|m| {
        m.objects
            .get(&object)
            .and_then(|o| o.placed.geometry.anchor())
    });
    Effect::new(move || {
        if matches!(state.get(), MapState::Ready(_))
            && let Some(at) = pin
        {
            show_at(handle, at);
        }
    });
    // [impl->dsn~crew-workspace~4]
    // The crew sees where they are in relation to the pin; the position stays on the device.
    let following = RwSignal::new(false);
    let said = RwSignal::new(None::<&'static str>);
    let toggle = move |_| {
        let Some((module, map)) = handle.with_value(Clone::clone) else {
            return;
        };
        if following.get_untracked() {
            let _ = call(&module, "stopFollowingMe", &[map]);
            following.set(false);
            said.set(None);
            return;
        }
        let Some([lng, lat]) = pin else { return };
        following.set(true);
        said.set(Some(text::map_locating()));
        leptos::task::spawn_local(async move {
            let args = [
                map,
                JsValue::from_f64(lng),
                JsValue::from_f64(lat),
                JsValue::from_str(text::my_position()),
            ];
            let result = call_async(&module, "followMe", &args).await;
            let _ = said.try_set(match result {
                Ok(_) => Some(text::my_position_shown()),
                Err(e) => {
                    let _ = following.try_set(false);
                    Some(if e.as_string().as_deref() == Some("denied") {
                        text::map_locate_denied()
                    } else {
                        text::map_locate_failed()
                    })
                }
            });
        });
    };
    view! {
        <div class="place-map">
            <MapFrame node state />
        </div>
        {pin.filter(|_| locate).map(|_| view! {
            <div class="row place-map__me">
                <button type="button" class="button button--small button--with-icon"
                    aria-pressed=move || following.get().to_string()
                    disabled=move || !matches!(state.get(), MapState::Ready(_))
                    on:click=toggle>
                    <crate::shell::ui::Icon name="crosshair" />{text::my_position_show()}
                </button>
                <p role="status" class="hint">{move || said.get()}</p>
            </div>
        })}
    }
}

// [impl->dsn~situation-map~5]
/// The overview's map tile (ADR-0067): the map with the objects, moved with two fingers
/// (one scrolls the page), with the number of objects and where the region comes from. It
/// keeps the region on the device like the Lagekarte.
#[component]
pub fn MapPreview(core: Handle, revision: RwSignal<u64>) -> impl IntoView {
    let s = situation(core, revision);
    let node = NodeRef::<leptos::html::Div>::new();
    let (handle, state) = mount_map(core, node, s, true);
    view! {
        <div class="tile__map">
            <MapFrame node state />
        </div>
        // Sentences, not tags: a tag holds a word or two (architecture 8.6.5).
        <ul class="tile__facts">
            <li id="overview-objects">{move || text::summary_map(s.map.with(|m| m.objects.len()))}</li>
            <li class="hint" data-from=move || match state.get() {
                MapState::Ready(from) if from == text::map_from_device() => "device",
                MapState::Ready(_) => "server",
                MapState::Loading => "loading",
                MapState::Unavailable => "unavailable",
            }>{move || match state.get() {
                MapState::Ready(from) => from,
                MapState::Loading => text::map_loading(),
                MapState::Unavailable => text::map_unavailable(),
            }}</li>
        </ul>
        <OfflineRegion core state handle />
    }
}

/// What the lists ask of the map on the same page (ADR-0095, ADR-0099).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapAsk {
    /// Choose this object and centre the map on it.
    Show(String),
}

/// The channel of [`MapAsk`]s on *Führung & Raum*, a Leptos context. Each ask has a number
/// of its own, so asking the same twice still reaches the editor. Where the page is in
/// tabs, an ask shows the map's part first.
#[derive(Clone, Copy)]
pub struct MapAsks(
    RwSignal<Option<(u32, MapAsk)>>,
    Option<crate::shell::ui::PageTabs>,
);

impl MapAsks {
    pub fn ask(self, what: MapAsk) {
        if let Some(tabs) = self.1 {
            tabs.show(MAP_TAB);
        }
        self.0
            .update(|last| *last = Some((last.as_ref().map_or(0, |(n, _)| n + 1), what)));
    }
}

/// The map's part of *Führung & Raum* and of *Lage* (`nav::View::tabs`).
const MAP_TAB: &str = "map";

// [impl->dsn~command-lage~1]
/// The [`MapAsks`] of this page: the one there is, or a new one, for the lists of *Lage*
/// to show a unit or a UHS on its map (ADR-0099). Each package's sections may ask first.
pub fn map_asks() -> MapAsks {
    // One per page: a channel left from the page shown before (its signals gone with it)
    // never carries the asks of this one.
    let tabs = use_context::<crate::shell::ui::PageTabs>();
    use_context::<MapAsks>()
        .filter(|asks| asks.1.map(|t| t.0) == tabs.map(|t| t.0) && !asks.0.is_disposed())
        .unwrap_or_else(|| {
            let asks = MapAsks(RwSignal::new(None), tabs);
            provide_context(asks);
            asks
        })
}

/// *Auf der Karte* for the object `object` (a map object ID, e.g. `unit:RTW 1`) of
/// `name`, where it is placed; for the lists of *Lage*.
#[component]
pub fn ShowOnMap(object: String, #[prop(into)] name: String) -> impl IntoView {
    let asks = map_asks();
    view! {
        <crate::shell::ui::IconButton icon="map-pin" word=text::map_show()
            label=text::map_show_label(&name)
            on_click=Callback::new(move |()| asks.ask(MapAsk::Show(object.clone()))) />
    }
}

/// Where a point object is on the incident's map, if it is.
pub fn placed_point(core: Handle, object: &str) -> Option<[f64; 2]> {
    core.with_value(|c| SituationMap::from_events(&c.events(ordo_map::COMPARTMENT)))
        .objects
        .get(object)
        .and_then(|o| match o.placed.geometry {
            Geometry::Point(at) => Some(at),
            _ => None,
        })
}

/// The IDs of the objects on the incident's map.
pub fn placed_objects(core: Handle) -> std::collections::BTreeSet<String> {
    core.with_value(|c| SituationMap::from_events(&c.events(ordo_map::COMPARTMENT)))
        .objects
        .into_keys()
        .collect()
}

// [impl->dsn~situation-map~5]
// [impl->dsn~command-and-space~3]
/// *Vorbereitung – Führung & Raum* (ADR-0095, ADR-0097): the command structure (place 10)
/// and the map editor (20), side by side where the page is wide enough, then the
/// incident's map region (30) for those who may prepare it; the page's tabs come from the
/// view (`nav::View::tabs`). Opened to place something, it starts on the map.
pub fn preparation_sections(
    core: Handle,
    revision: RwSignal<u64>,
    preset: Option<(String, String)>,
) -> Vec<crate::shell::registry::Section> {
    let tabs = use_context::<crate::shell::ui::PageTabs>();
    if preset.is_some()
        && let Some(tabs) = tabs
    {
        tabs.show(MAP_TAB);
    }
    provide_context(MapAsks(RwSignal::new(None), tabs));
    let manage_map = core::permitted(core, revision, core::permission::MANAGE_MAP).get_untracked();
    let mut sections = vec![
        (
            10,
            view! { <crate::shared::command::LeadershipView core revision /> }.into_any(),
        ),
        (20, view! { <MapEditor core revision preset /> }.into_any()),
    ];
    if manage_map {
        sections.push((
            30,
            view! { <crate::shared::map_region::MapRegionView core revision /> }.into_any(),
        ));
    }
    sections
}

/// The record that opens *Vorbereitung – Führung & Raum* to place one object:
/// `place:<kind>:<ID>`.
const PLACE: &str = "place:";

/// The route of *Vorbereitung – Führung & Raum*, with a [`place_record`] or none.
pub fn editor_route(record: Option<&str>) -> Route {
    match record {
        Some(r) => Route::record("command.prepare", "map", r),
        None => Route::view("command.prepare", "map"),
    }
}

/// The record that opens the editor to place `reference` of `kind`, e.g. a UHS.
pub fn place_record(kind: ObjectKind, reference: &str) -> String {
    format!("{PLACE}{}:{reference}", place_kind(kind))
}

/// What to place, from a record made by [`place_record`].
pub fn preset(record: &str) -> Option<(String, String)> {
    let (kind, reference) = record.strip_prefix(PLACE)?.split_once(':')?;
    (["unit", "aid_station", "position", "task"].contains(&kind) && !reference.is_empty())
        .then(|| (kind.to_owned(), reference.to_owned()))
}

/// The kind as the place panel's choice names it.
fn place_kind(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Unit => "unit",
        ObjectKind::AidStation => "aid_station",
        ObjectKind::Position => "position",
        ObjectKind::Task => "task",
        ObjectKind::Symbol => "symbol",
        ObjectKind::Incident | ObjectKind::Drawing => "incident",
    }
}

/// The editor page's tools (ADR-0064).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Select,
    Place,
    Area,
    Line,
}

impl Tool {
    const ALL: [Self; 4] = [Self::Select, Self::Place, Self::Area, Self::Line];

    fn label(self) -> &'static str {
        match self {
            Self::Select => text::tool_select(),
            Self::Place => text::tool_place(),
            Self::Area => text::tool_area(),
            Self::Line => text::tool_line(),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Select => "mouse-pointer-2",
            Self::Place => "map-pin",
            Self::Area => "pentagon",
            Self::Line => "spline",
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Select => "tool-select",
            Self::Place => "tool-place",
            Self::Area => "tool-area",
            Self::Line => "tool-line",
        }
    }

    /// The shape a drawing tool draws.
    fn shape(self) -> Option<ordo_map::Shape> {
        match self {
            Self::Area => Some(ordo_map::Shape::Area),
            Self::Line => Some(ordo_map::Shape::Line),
            Self::Select | Self::Place => None,
        }
    }
}

/// The first category the profile has for `shape`.
fn first_category(shape: ordo_map::Shape) -> String {
    DRAWINGS
        .categories
        .iter()
        .find(|c| c.shape == shape)
        .map(|c| c.id.clone())
        .unwrap_or_default()
}

/// The preview of a shape being drawn: its corners, and the line or ring so far.
fn draft(corners: &[[f64; 2]], shape: ordo_map::Shape) -> Vec<serde_json::Value> {
    let mut features: Vec<serde_json::Value> = corners
        .iter()
        .map(|p| serde_json::json!({ "type": "Feature", "properties": {}, "geometry": Geometry::Point(*p) }))
        .collect();
    if corners.len() >= 2 {
        let line = if shape == ordo_map::Shape::Area && corners.len() >= 3 {
            ordo_map::drawings::closed_ring(corners)
        } else {
            corners.to_vec()
        };
        features.push(serde_json::json!({ "type": "Feature", "properties": {}, "geometry": Geometry::LineString(line) }));
    }
    features
}

// [impl->dsn~situation-map~5]
// [impl->dsn~map-drawing~2]
/// *Karte bearbeiten* (ADR-0064): the map as large as the page allows, a toolbar above it,
/// the tool's panel and the list below. Every tap sets what the tool sets; the button
/// "… in Kartenmitte …" does the same at the crosshair, which the keyboard moves.
#[component]
pub fn MapEditor(
    core: Handle,
    revision: RwSignal<u64>,
    /// Opened to place one object: the place panel's kind and reference.
    #[prop(default = None)]
    preset: Option<(String, String)>,
) -> impl IntoView {
    let s = situation(core, revision);
    let node = NodeRef::<leptos::html::Div>::new();
    let (handle, state) = mount_map(core, node, s, false);
    let tool = RwSignal::new(if preset.is_some() {
        Tool::Place
    } else {
        Tool::Select
    });
    // Select: the chosen object, and whether Terra Draw is reshaping it.
    let chosen = RwSignal::new(None::<String>);
    let reshaping = RwSignal::new(false);
    // Area and line: the corners so far, the category, the name, and the drawing being
    // drawn again, if any.
    let corners = RwSignal::new(Vec::<[f64; 2]>::new());
    let category = RwSignal::new(first_category(ordo_map::Shape::Area));
    let name = RwSignal::new(String::new());
    let redraw = RwSignal::new(None::<String>);
    // Place: what.
    let (preset_kind, preset_reference) =
        preset.unwrap_or_else(|| ("incident".to_owned(), String::new()));
    let kind = RwSignal::new(preset_kind);
    let reference = RwSignal::new(preset_reference);
    let label = RwSignal::new(String::new());
    let status = RwSignal::new(None::<String>);
    let error = RwSignal::new(None::<&'static str>);

    let object = move |id: &str| s.map.with_untracked(|m| m.objects.get(id).cloned());
    let end_reshape = move || {
        if reshaping.get_untracked() {
            let _ = with_map(handle, "stopReshaping", &[]);
            reshaping.set(false);
        }
    };
    let reset = move || {
        end_reshape();
        chosen.set(None);
        corners.set(Vec::new());
        redraw.set(None);
        error.set(None);
    };
    let set_tool = move |t: Tool| {
        reset();
        status.set(None);
        if let Some(shape) = t.shape()
            && DRAWINGS.get(&category.get_untracked()).map(|c| c.shape) != Some(shape)
        {
            category.set(first_category(shape));
        }
        tool.set(t);
    };
    // Choosing an object; a drawing goes to Terra Draw to be reshaped by pointer.
    let choose = Callback::new(move |id: String| {
        reset();
        tool.set(Tool::Select);
        let Some(o) = object(&id) else { return };
        chosen.set(Some(id.clone()));
        status.set(Some(text::map_chosen(&o.placed.label)));
        if o.placed.kind != ObjectKind::Drawing {
            return;
        }
        let line = o
            .placed
            .reference
            .as_deref()
            .and_then(|r| DRAWINGS.get(r))
            .and_then(|c| serde_json::to_value(c.line).ok())
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        let geometry = serde_json::to_string(&o.placed.geometry).unwrap_or_default();
        let Some((module, map)) = handle.with_value(Clone::clone) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let args = [
                map,
                JsValue::from_str(&id),
                JsValue::from_str(&geometry),
                JsValue::from_str(&line),
            ];
            match call_async(&module, "reshape", &args).await {
                Ok(_) if chosen.get_untracked().as_deref() == Some(&id) => reshaping.set(true),
                Ok(_) => {
                    let _ = call(&module, "stopReshaping", &args[..1]);
                }
                Err(_) => error.set(Some(text::map_reshape_failed())),
            }
        });
    });
    // Placing what the panel says at `at`.
    let place_at = move |at: [f64; 2]| {
        let object_kind = object_kind(&kind.get_untracked());
        let reference_value = reference.get_untracked();
        if object_kind != ObjectKind::Incident && reference_value.is_empty() {
            error.set(Some(text::map_place_missing()));
            return;
        }
        let typed = label.get_untracked().trim().to_owned();
        let shown = if object_kind == ObjectKind::Incident
            || (object_kind == ObjectKind::Symbol && !typed.is_empty())
        {
            typed
        } else {
            place_choices(core, object_kind)
                .into_iter()
                .find(|(id, _)| *id == reference_value)
                .map(|(_, name)| name)
                .unwrap_or_default()
        };
        // [impl->dsn~tactical-symbols~2]
        // A symbol of its own gets an ID of its own: one symbol can be placed many times.
        let object = if object_kind == ObjectKind::Symbol {
            match core::new_ulid() {
                Some(id) => ObjectKind::Symbol.object_id(&id.to_string()),
                None => return,
            }
        } else {
            object_kind.object_id(&reference_value)
        };
        let placed = ObjectPlaced {
            object,
            kind: object_kind,
            reference: (object_kind != ObjectKind::Incident).then_some(reference_value),
            label: if shown.is_empty() {
                text::incident_location().to_owned()
            } else {
                shown
            },
            geometry: Geometry::Point(at),
        };
        if place(core, revision, &placed) {
            error.set(None);
            status.set(Some(text::map_placed(&placed.label)));
        } else {
            error.set(Some(text::map_place_missing()));
        }
    };
    // Moving the chosen point object to `at`.
    let move_to = move |at: [f64; 2]| {
        let Some(o) = chosen.get_untracked().and_then(|id| object(&id)) else {
            status.set(Some(text::map_tap_to_choose().to_owned()));
            return;
        };
        if !matches!(o.placed.geometry, Geometry::Point(_)) {
            return;
        }
        let moved = ObjectPlaced {
            geometry: Geometry::Point(at),
            ..o.placed.clone()
        };
        if place(core, revision, &moved) {
            status.set(Some(text::map_moved(&o.placed.label)));
        }
    };
    // What a tap at `at` does, with the object hit (and whether it is a point).
    let at_point = move |at: [f64; 2], hit: Option<(String, bool)>| match tool.get_untracked() {
        Tool::Select => {
            if reshaping.get_untracked() {
                return;
            }
            let current = chosen.get_untracked();
            let current_is_point = current
                .as_deref()
                .and_then(object)
                .is_some_and(|o| matches!(o.placed.geometry, Geometry::Point(_)));
            match hit {
                Some((id, _)) if current.as_ref() == Some(&id) => {}
                // With a symbol chosen, a tap into an area moves it there; another symbol
                // is chosen instead.
                Some((id, point)) if !current_is_point || point => choose.run(id),
                _ if current_is_point => move_to(at),
                _ => status.set(Some(text::map_tap_to_choose().to_owned())),
            }
        }
        Tool::Place => place_at(at),
        Tool::Area | Tool::Line => {
            corners.update(|c| c.push(at));
            error.set(None);
        }
    };
    let at_centre = move || match map_centre(handle) {
        Some(at) => at_point(at, None),
        None => error.set(Some(text::map_unavailable())),
    };
    // [impl->dsn~command-and-space~3]
    // Asks from the lists on the same page: show an object; the editor comes into view
    // with focus on its panel. A position is placed in its own dialog (ADR-0117).
    let section = NodeRef::<leptos::html::Section>::new();
    let panel_title = NodeRef::<leptos::html::H3>::new();
    if let Some(asks) = use_context::<MapAsks>() {
        Effect::new(move |seen: Option<Option<u32>>| {
            let current = asks.0.get();
            let number = current.as_ref().map(|(n, _)| *n);
            // Not on the first run: only an ask made while the page is open.
            if seen.is_none() || number == seen.flatten() {
                return number;
            }
            let Some((_, what)) = current else {
                return number;
            };
            let MapAsk::Show(id) = what;
            untrack(|| {
                choose.run(id.clone());
                if let Some(Geometry::Point(at)) = object(&id).map(|o| o.placed.geometry) {
                    show_at(handle, at);
                }
            });
            // Once the map's tab shows (narrow screens): focus first, then the editor's top
            // into view, so the map shows above the panel that has the focus.
            request_animation_frame(move || {
                if let Some(el) = panel_title.get_untracked() {
                    let _ = el.focus();
                }
                if let Some(el) = section.get_untracked() {
                    el.scroll_into_view();
                }
            });
            number
        });
    }
    // Taps on the map, once it is there.
    let tapping = StoredValue::new(false);
    Effect::new(move || {
        if !matches!(state.get(), MapState::Ready(_)) || tapping.get_value() {
            return;
        }
        let on_tap = wasm_bindgen::closure::Closure::<dyn FnMut(f64, f64, JsValue, bool)>::new(
            move |lng: f64, lat: f64, hit: JsValue, point: bool| {
                at_point([lng, lat], hit.as_string().map(|h| (h, point)));
            },
        );
        // The map owns the handler; it goes with the map.
        let _ = with_map(handle, "onTap", &[on_tap.into_js_value()]);
        tapping.set_value(true);
    });
    // [impl->dsn~map-drawing~2]
    // With a mouse, a crosshair says a click places or draws here.
    Effect::new(move || {
        let tool = tool.get();
        if matches!(state.get(), MapState::Ready(_)) {
            let cursor = match tool {
                Tool::Place | Tool::Area | Tool::Line => JsValue::from_str("crosshair"),
                Tool::Select => JsValue::NULL,
            };
            let _ = with_map(handle, "setTapCursor", &[cursor]);
        }
    });
    // The preview: corners and shape so far, and a ring around a chosen symbol.
    Effect::new(move || {
        let shape = tool.get().shape().unwrap_or(ordo_map::Shape::Area);
        let mut features = corners.with(|c| draft(c, shape));
        if !reshaping.get()
            && let Some(o) = chosen
                .get()
                .and_then(|id| s.map.with(|m| m.objects.get(&id).cloned()))
            && let Geometry::Point(p) = o.placed.geometry
        {
            features.push(serde_json::json!({ "type": "Feature", "properties": { "chosen": true }, "geometry": Geometry::Point(p) }));
        }
        let json = serde_json::json!({ "type": "FeatureCollection", "features": features });
        let _ = with_map(handle, "setDraft", &[JsValue::from_str(&json.to_string())]);
    });
    // Saving a reshaped drawing as one event.
    let apply = move |_| {
        let Some(o) = chosen.get_untracked().and_then(|id| object(&id)) else {
            return;
        };
        let geometry = with_map(handle, "reshaped", &[])
            .and_then(|g| g.as_string())
            .and_then(|g| serde_json::from_str::<Geometry>(&g).ok());
        let Some(geometry) = geometry else {
            error.set(Some(text::map_reshape_failed()));
            return;
        };
        let reshaped = ObjectPlaced {
            geometry,
            ..o.placed.clone()
        };
        if place(core, revision, &reshaped) {
            reset();
            status.set(Some(text::map_reshaped(&o.placed.label)));
        } else {
            error.set(Some(text::map_reshape_failed()));
        }
    };
    let discard = move |_| {
        reset();
        status.set(None);
    };
    // Drawing the chosen drawing again, corner by corner, under the same ID.
    let draw_again = move |_| {
        let Some(o) = chosen.get_untracked().and_then(|id| object(&id)) else {
            return;
        };
        let category_of = o.placed.reference.as_deref().and_then(|r| DRAWINGS.get(r));
        let Some(c) = category_of else { return };
        reset();
        tool.set(match c.shape {
            ordo_map::Shape::Area => Tool::Area,
            ordo_map::Shape::Line => Tool::Line,
        });
        category.set(c.id.clone());
        name.set(o.placed.label.clone());
        redraw.set(Some(o.placed.object.clone()));
        status.set(Some(text::draw_redraw(&o.placed.label)));
    };
    let remove_chosen = move |_| {
        let Some(o) = chosen.get_untracked().and_then(|id| object(&id)) else {
            return;
        };
        reset();
        remove(core, revision, &o.placed.object);
        status.set(Some(text::map_removed(&o.placed.label)));
    };
    let finish = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(c) = DRAWINGS.get(&category.get_untracked()).cloned() else {
            return;
        };
        let points = corners.get_untracked();
        if points.len() < c.shape.min_points() {
            error.set(Some(match c.shape {
                ordo_map::Shape::Area => text::draw_too_few_area(),
                ordo_map::Shape::Line => text::draw_too_few_line(),
            }));
            return;
        }
        let object = match redraw.get_untracked() {
            Some(id) => id,
            None => match core::new_ulid() {
                Some(id) => ObjectKind::Drawing.object_id(&id.to_string()),
                None => return,
            },
        };
        let given = name.get_untracked().trim().to_owned();
        let placed = ObjectPlaced {
            object,
            kind: ObjectKind::Drawing,
            reference: Some(c.id.clone()),
            label: if given.is_empty() {
                c.label.clone()
            } else {
                given
            },
            geometry: match c.shape {
                ordo_map::Shape::Area => {
                    Geometry::Polygon(vec![ordo_map::drawings::closed_ring(&points)])
                }
                ordo_map::Shape::Line => Geometry::LineString(points),
            },
        };
        if place(core, revision, &placed) {
            corners.set(Vec::new());
            redraw.set(None);
            name.set(String::new());
            error.set(None);
            status.set(Some(text::map_drawn(&placed.label)));
        } else {
            error.set(Some(text::map_place_missing()));
        }
    };

    let toolbar = move || {
        Tool::ALL
            .into_iter()
            .map(|t| {
                view! {
                    <button id=t.id() type="button" class="map-tool"
                        aria-pressed=move || (tool.get() == t).to_string()
                        on:click=move |_| set_tool(t)>
                        <Icon name=t.icon() />{t.label()}
                    </button>
                }
            })
            .collect_view()
    };
    let select_panel = move || {
        let Some(o) = chosen
            .get()
            .and_then(|id| s.map.with(|m| m.objects.get(&id).cloned()))
        else {
            return view! { <p class="hint">{text::map_tap_to_choose()}</p> }.into_any();
        };
        let title = format!("{} · {}", o.placed.label, kind_label(&o.placed));
        if o.placed.kind == ObjectKind::Drawing {
            return view! {
                <p class="map-panel__chosen"><strong>{title}</strong></p>
                <p class="hint">{text::reshape_hint()}</p>
                <div class="row">
                    <button type="button" class="button button--primary" disabled=move || !reshaping.get() on:click=apply>{text::reshape_apply()}</button>
                    <button type="button" class="button button--quiet" on:click=discard>{text::reshape_discard()}</button>
                    <button type="button" class="button" on:click=draw_again>{text::reshape_redraw()}</button>
                    <button type="button" class="button button--quiet" on:click=remove_chosen>{text::map_remove()}</button>
                </div>
            }
            .into_any();
        }
        view! {
            <p class="map-panel__chosen"><strong>{title}</strong></p>
            <p class="hint">{text::map_move_hint()}</p>
            <div class="row">
                <button type="button" class="button button--primary" on:click=move |_| at_centre()>{text::map_move_centre()}</button>
                <button type="button" class="button button--quiet" on:click=discard>{text::map_deselect()}</button>
                <button type="button" class="button button--quiet" on:click=remove_chosen>{text::map_remove()}</button>
            </div>
        }
        .into_any()
    };
    let place_panel = move || {
        view! {
            <p class="hint">{text::map_place_hint()}</p>
            <div class="form--inline">
                <div class="field">
                    <label for="place-kind">{text::map_place_kind()}</label>
                    <select id="place-kind" prop:value=move || kind.get() on:change=move |ev| {
                        kind.set(event_target_value(&ev));
                        reference.set(String::new());
                    }>
                        {[("incident", text::incident_location()), ("unit", text::tab_resources()), ("aid_station", text::aid_station_title()), ("position", text::position()), ("task", text::task_text()), ("symbol", text::map_kind_symbol())]
                            .into_iter()
                            .map(|(id, name)| view! { <option value=id selected=move || kind.get() == id>{name}</option> })
                            .collect_view()}
                    </select>
                </div>
                // [impl->dsn~tactical-symbols~2]
                // Every symbol of the profile, by topic (MAP-10), with a label if wanted.
                <Show when=move || kind.get() == "symbol">
                    <div class="field">
                        <label for="place-symbol">{text::map_kind_symbol()}</label>
                        <select id="place-symbol" prop:value=move || reference.get() on:change=move |ev| reference.set(event_target_value(&ev))>
                            <option value="" selected=move || reference.get().is_empty()>{text::map_place_choose()}</option>
                            {SYMBOLS.by_group().into_iter().map(|(g, list)| view! {
                                <optgroup label=g.label.clone()>
                                    {list.into_iter().map(|s| {
                                        let mine = s.id.clone();
                                        view! { <option value=s.id.clone() selected=move || reference.get() == mine>{s.label.clone()}</option> }
                                    }).collect_view()}
                                </optgroup>
                            }).collect_view()}
                        </select>
                    </div>
                    <div class="field">
                        <label for="place-symbol-label">{text::map_symbol_label()}</label>
                        <input id="place-symbol-label" type="text" autocomplete="off" bind:value=label />
                    </div>
                </Show>
                <Show
                    when=move || kind.get() != "incident" && kind.get() != "symbol"
                    fallback=move || (kind.get() == "incident").then(|| view! {
                        <div class="field">
                            <label for="place-label">{text::map_place_label()}</label>
                            <input id="place-label" type="text" autocomplete="off" bind:value=label />
                        </div>
                    })
                >
                    <div class="field">
                        <label for="place-reference">{text::map_place_which()}</label>
                        <select id="place-reference" prop:value=move || reference.get() on:change=move |ev| reference.set(event_target_value(&ev))>
                            <option value="" selected=move || reference.get().is_empty()>{text::map_place_choose()}</option>
                            // Each option says whether it is chosen: when the list is drawn
                            // anew (a sync), the browser would otherwise show the first one.
                            {move || {
                                revision.track();
                                place_choices(core, object_kind(&kind.get())).into_iter().map(|(id, name)| {
                                    let mine = id.clone();
                                    view! { <option value=id selected=move || reference.get() == mine>{name}</option> }
                                }).collect_view()
                            }}
                        </select>
                    </div>
                </Show>
            </div>
            <div class="row">
                <button type="button" class="button button--primary" on:click=move |_| at_centre()>{text::map_place_submit()}</button>
            </div>
        }
    };
    let draw_panel = move || {
        let shape = tool.get().shape().unwrap_or(ordo_map::Shape::Area);
        view! {
            {move || redraw.get().map(|_| view! { <p class="map-panel__chosen"><strong>{move || text::draw_redraw(name.get())}</strong></p> })}
            <p class="hint">{text::draw_hint()}</p>
            <form class="form draw-form" novalidate on:submit=finish>
                <div class="form--inline">
                    <div class="field">
                        <label for="draw-category">{text::draw_category()}</label>
                        <select id="draw-category" on:change=move |ev| category.set(event_target_value(&ev))>
                            {DRAWINGS.categories.iter().filter(|c| c.shape == shape).map(|c| {
                                let id = c.id.clone();
                                view! { <option value=c.id.clone() selected=move || category.get() == id>{c.label.clone()}</option> }
                            }).collect_view()}
                        </select>
                    </div>
                    <div class="field">
                        <label for="draw-label">{text::map_place_label()}</label>
                        <input id="draw-label" type="text" autocomplete="off" bind:value=name />
                    </div>
                </div>
                <p class="draw-form__count" role="status">{move || text::draw_corners(corners.with(Vec::len))}</p>
                <div class="row">
                    <button type="button" class="button" on:click=move |_| at_centre()><Icon name="crosshair" />{text::draw_add_corner()}</button>
                    <button type="button" class="button button--quiet" on:click=move |_| corners.update(|c| { c.pop(); }) disabled=move || corners.with(Vec::is_empty)>{text::draw_undo()}</button>
                    <button type="button" class="button button--quiet" on:click=move |_| { reset(); name.set(String::new()); } disabled=move || corners.with(Vec::is_empty) && redraw.with(Option::is_none)>{text::draw_cancel()}</button>
                    <button type="submit" class="button button--primary">{text::draw_finish()}</button>
                </div>
            </form>
        }
    };
    view! {
        <section class="card situation map-editor" aria-labelledby="map-editor-title" node_ref=section>
            <h2 id="map-editor-title">{text::map_edit()}</h2>
            <p class="hint">{text::map_edit_hint()}</p>
            <Show
                when=move || s.editable.get()
                fallback=|| view! { <p class="notice">{text::map_edit_not_allowed()}</p> }
            >
                <div class="map-tools" role="group" aria-label=text::map_tools()>{toolbar}</div>
            </Show>
            <MapStateLine state />
            <MapFrame node state crosshair=true />
            <Show when=move || s.editable.get()>
                <div class="map-panel" data-tool=move || format!("{:?}", tool.get()).to_lowercase()>
                    <h3 id="map-panel-title" tabindex="-1" node_ref=panel_title>{move || tool.get().label()}</h3>
                    {move || match tool.get() {
                        Tool::Select => select_panel().into_any(),
                        Tool::Place => place_panel().into_any(),
                        Tool::Area | Tool::Line => draw_panel().into_any(),
                    }}
                    <p role="alert" class="error">{move || error.get()}</p>
                    <p role="status" class="map-panel__status">{move || status.get()}</p>
                </div>
            </Show>
            <div class="row"><LocateButton handle state /></div>
            // [impl->dsn~address-search~1]
            <Show when=move || s.editable.get()>
                <crate::shell::address::AddressSearch core revision id="editor"
                    on_choose=Callback::new(move |(at, _): crate::shell::address::Chosen| show_at(handle, at)) />
            </Show>
            <ObjectList core revision s handle edit=Some(choose) />
        </section>
    }
}

/// The object kind of the place panel's choice.
fn object_kind(choice: &str) -> ObjectKind {
    match choice {
        "unit" => ObjectKind::Unit,
        "aid_station" => ObjectKind::AidStation,
        "position" => ObjectKind::Position,
        "task" => ObjectKind::Task,
        "symbol" => ObjectKind::Symbol,
        _ => ObjectKind::Incident,
    }
}

/// What can be placed of a kind: (reference, name).
fn place_choices(core: Handle, kind: ObjectKind) -> Vec<(String, String)> {
    match kind {
        ObjectKind::Unit => core.with_value(|c| {
            ordo_units::UnitRegister::from_events(&c.events(ordo_units::COMPARTMENT))
                .present()
                .map(|u| (u.unit.clone(), u.unit.clone()))
                .collect()
        }),
        ObjectKind::AidStation => crate::med::aid_station::aid_station_list(core)
            .into_iter()
            .map(|u| (u.id, u.name))
            .collect(),
        ObjectKind::Position => {
            crate::shared::command::position_choices(&crate::shared::command::structure(core))
        }
        // Each open Auftrag (ADR-0081).
        ObjectKind::Task => crate::shared::tasks::task_list(core)
            .tasks
            .values()
            .filter(|t| t.status.is_open())
            .map(|t| (t.given.task.clone(), crate::shared::tasks::label(t)))
            .collect(),
        ObjectKind::Symbol => SYMBOLS
            .by_group()
            .into_iter()
            .flat_map(|(_, list)| list)
            .map(|s| (s.id.clone(), s.label.clone()))
            .collect(),
        ObjectKind::Incident | ObjectKind::Drawing => Vec::new(),
    }
}

// [impl->dsn~situation-map~5]
/// Keeping the map region on the device for use without network (MAP-2).
/// The incident's ULID and the map ticket as arguments for the glue module (`null` when
/// missing).
fn region_args(core: Handle) -> (JsValue, JsValue) {
    let incident = core::incident_ulid(core).map_or(JsValue::NULL, |i| JsValue::from_str(&i));
    let ticket = core::map_ticket(core).map_or(JsValue::NULL, |(_, t)| JsValue::from_str(&t));
    (incident, ticket)
}

/// Asks the glue whether the server has the region and whether the device keeps it; saves
/// it with `auto_save` when the server has it and the device does not.
fn refresh_state(core: Handle, module: JsValue, auto_save: Option<Callback<()>>) {
    leptos::task::spawn_local(async move {
        let (incident, ticket) = region_args(core);
        if let Ok(s) = call_async(&module, "offlineState", &[incident, ticket]).await {
            let server = js_sys::Reflect::get(&s, &"server".into())
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let device = js_sys::Reflect::get(&s, &"device".into())
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            if server
                && device <= 0.0
                && let Some(f) = auto_save
            {
                f.run(());
            }
        }
    });
}

/// Where an object is on the map, if it is there: longitude, latitude.
pub fn placed_at(core: Handle, object: &str) -> Option<[f64; 2]> {
    core.with_value(|c| {
        SituationMap::from_events(&c.events(ordo_map::COMPARTMENT))
            .objects
            .get(object)
            .and_then(|o| o.placed.geometry.anchor())
    })
}

// [impl->dsn~reports~5]
/// Puts the pin of an Auftrag on the map, or moves it (REP-4): `object` is its map object
/// ([`crate::shared::tasks::pin_object`]); also a position's place (ADR-0117).
pub fn set_pin(
    core: Handle,
    revision: RwSignal<u64>,
    object: &str,
    label: &str,
    at: [f64; 2],
) -> bool {
    let (kind, reference) = match object.split_once(':') {
        Some(("task", r)) => (ObjectKind::Task, r),
        Some(("position", r)) => (ObjectKind::Position, r),
        _ => return false,
    };
    place(
        core,
        revision,
        &ObjectPlaced {
            object: object.to_owned(),
            kind,
            reference: Some(reference.to_owned()),
            label: label.to_owned(),
            geometry: Geometry::Point(at),
        },
    )
}

/// Takes the pin of an Auftrag or a position off the map; the map event stays.
pub fn remove_pin(core: Handle, revision: RwSignal<u64>, object: &str) {
    remove(core, revision, object);
}

// [impl->dsn~reports~5]
/// Sets a pin on the same form (REP-1): an address search, then a small map where a tap
/// sets the pin and "Pin in Kartenmitte setzen" sets it from the keyboard. The map moves
/// with two fingers, so one finger scrolls the page. `id` prefixes the element IDs.
#[component]
pub fn PinPicker(
    core: Handle,
    revision: RwSignal<u64>,
    #[prop(into)] id: String,
    pin: RwSignal<Option<[f64; 2]>>,
) -> impl IntoView {
    let s = situation(core, revision);
    let node = NodeRef::<leptos::html::Div>::new();
    let (handle, state) = mount_map(core, node, s, true);
    let tapping = StoredValue::new(false);
    Effect::new(move || {
        if !matches!(state.get(), MapState::Ready(_)) || tapping.get_value() {
            return;
        }
        let on_tap = wasm_bindgen::closure::Closure::<dyn FnMut(f64, f64, JsValue, bool)>::new(
            move |lng: f64, lat: f64, _hit: JsValue, _point: bool| pin.set(Some([lng, lat])),
        );
        // The map owns the handler; it goes with the map; a click sets the pin.
        let _ = with_map(handle, "onTap", &[on_tap.into_js_value()]);
        let _ = with_map(handle, "setTapCursor", &[JsValue::from_str("crosshair")]);
        tapping.set_value(true);
        // A pin set before (moving one): the map starts there.
        if let Some(at) = pin.get_untracked() {
            show_at(handle, at);
        }
    });
    // The pin, marked as the editor marks a chosen object.
    Effect::new(move || {
        let ready = matches!(state.get(), MapState::Ready(_));
        let features: Vec<serde_json::Value> = pin
            .get()
            .map(|p| serde_json::json!({ "type": "Feature", "properties": { "chosen": true }, "geometry": Geometry::Point(p) }))
            .into_iter()
            .collect();
        if ready {
            let json = serde_json::json!({ "type": "FeatureCollection", "features": features });
            let _ = with_map(handle, "setDraft", &[JsValue::from_str(&json.to_string())]);
        }
    });
    let at_centre = move |_| {
        if let Some(at) = map_centre(handle) {
            pin.set(Some(at));
        }
    };
    let choose = Callback::new(move |(at, _): crate::shell::address::Chosen| {
        pin.set(Some(at));
        show_at(handle, at);
    });
    let hint = format!("{id}-pin-hint");
    let described = hint.clone();
    view! {
        <div class="pin-picker">
            <crate::shell::address::AddressSearch core revision id=id.clone() on_choose=choose />
            <p id=hint class="hint">{text::pin_hint()}</p>
            <div class="place-map">
                <MapFrame node state crosshair=true />
            </div>
            <p role="status" class="pin-picker__state">
                {move || pin.get().map_or_else(|| text::pin_none().to_owned(), |p| text::pin_at(coordinates(&Geometry::Point(p))))}
            </p>
            <div class="row">
                <button id=format!("{id}-pin-centre") type="button" class="button button--small"
                    aria-describedby=described
                    disabled=move || !matches!(state.get(), MapState::Ready(_))
                    on:click=at_centre>
                    <Icon name="crosshair" />{text::pin_at_centre()}
                </button>
                <Show when=move || pin.with(Option::is_some)>
                    <button type="button" class="button button--small button--quiet"
                        on:click=move |_| pin.set(None)>
                        {text::pin_clear()}
                    </button>
                </Show>
            </div>
        </div>
    }
}

// [impl->dsn~situation-map~5]
/// The offline copy of the incident's map region (MAP-2, ADR-0065): saved by itself, once
/// per opening, when the server has a region the device does not keep yet. Nothing to
/// press; a line says when it is being saved or failed. Whether the map reads from the
/// device shows in the map's state line.
#[component]
fn OfflineRegion(core: Handle, state: RwSignal<MapState>, handle: MapHandle) -> impl IntoView {
    let message = RwSignal::new(None::<String>);
    let tried = StoredValue::new(false);
    let module = move || handle.with_value(|h| h.as_ref().map(|(m, _)| m.clone()));
    let auto_save = Callback::new(move |()| {
        let Some(m) = module() else { return };
        if tried.get_value() {
            return;
        }
        tried.set_value(true);
        message.set(Some(text::map_saving().to_owned()));
        leptos::task::spawn_local(async move {
            let (incident, ticket) = region_args(core);
            let done = match call_async(&m, "saveOffline", &[incident, ticket]).await {
                Ok(size) => text::map_saved(size.as_f64().unwrap_or(0.0)),
                Err(_) => text::map_save_failed().to_owned(),
            };
            let _ = message.try_set(Some(done));
        });
    });
    Effect::new(move || {
        if matches!(state.get(), MapState::Ready(_))
            && let Some(m) = module()
        {
            refresh_state(core, m, Some(auto_save));
        }
    });
    view! { <p class="offline-region hint" role="status">{move || message.get()}</p> }
}
