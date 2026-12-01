//! The Med package's views (ADR-0019): patients and their records, orders, transports,
//! treatment places, staff requests, and the UHS the incident command sets up.

pub(crate) mod aid_station;
pub(crate) mod commands;
pub(crate) mod document;
pub(crate) mod flow;
pub(crate) mod gallery;
pub(crate) mod handover;
pub(crate) mod log;
pub(crate) mod orders;
pub(crate) mod overview;
pub(crate) mod patients;
pub(crate) mod places;
pub(crate) mod record;
pub(crate) mod staffing;
pub(crate) mod text;
pub(crate) mod transports;
pub(crate) mod triage;

use crate::shell::nav;

/// The workspaces of this part, in launcher order (ADR-0011, ADR-0061).
pub(crate) const WORKSPACES: &[nav::Workspace] = &[nav::Workspace {
    id: "med.stations",
    package: || crate::med::text::tab_med(),
    label: crate::med::text::ws_aid_station,
    requires: &["incident", "med.clinical"],
    permission: None,
    or_organisation: &[],
    views: &[
        // [impl->dsn~page-tabs~6]
        // The list column's tabs, shown by the page itself beside the record (ADR-0103).
        nav::View {
            tabs: &[
                nav::tab("list", crate::shared::text::patients_tab, 0),
                nav::tab("register", crate::shared::text::register_tab, 0),
                nav::PageTab {
                    short: Some(crate::med::text::staff_request_short),
                    ..nav::tab("staff", crate::med::text::staff_request_tab, 0)
                },
            ],
            own_tabs: true,
            ..nav::view(
                "patients",
                crate::med::text::patients_title,
                "patients",
                "users",
            )
        },
        nav::view(
            "orders",
            crate::med::text::orders,
            "orders",
            "clipboard-list",
        ),
        // The UHS are set up by the incident command (ADR-0086); here, their places.
        nav::view(
            "places",
            crate::med::text::places,
            "treatment places overview aid_station free full",
            "tent",
        ),
    ],
    hidden: false,
    accent: "med",
}];

use crate::shell::registry::{Package, PageArgs, Section};
use leptos::prelude::*;

// [impl->dsn~package-registry~1]
/// The Med package in the app's registry.
pub(crate) const PACKAGE: Package = Package {
    workspaces: WORKSPACES,
    provide: || {
        provide_context(patients::Drafts::default());
        provide_context(orders::Performers::default());
    },
    sections,
    conditions: |core| {
        let mut items = handover::bell(core);
        items.extend(staffing::bell(core));
        items.extend(transports::bell(core));
        items
    },
    messages: handover::messages,
    palette: commands::PALETTE,
    log: log::PART,
    gallery: gallery::PARTS,
    // [impl->dsn~resource-kinds~1]
    // The UHS among the Einsatzmittel (ADR-0105).
    resource_kinds: &[crate::shell::registry::ResourceKind {
        key: "aid_station",
        label: || crate::med::text::aid_station_kind(),
        count: aid_station::aid_station_count,
        items: aid_station::aid_station_items,
        create: aid_station::aid_station_create,
    }],
};

fn sections(a: &PageArgs, workspace: &str, view: &str) -> Vec<Section> {
    let PageArgs {
        core,
        revision,
        nav,
        record,
    } = *a;
    match (workspace, view) {
        ("med.stations", "orders") => vec![(
            0,
            view! { <orders::OrdersView core revision nav /> }.into_any(),
        )],
        // [impl->dsn~uhs-overview~3]
        // The places of every UHS (ADR-0086).
        ("med.stations", "places") => {
            vec![(
                0,
                view! { <overview::OverviewView core revision /> }.into_any(),
            )]
        }
        // [impl->dsn~crew-patients~1]
        // The crew's patients in its own workspace (ADR-0093).
        ("units.crew", "patients") => vec![(
            0,
            view! { <patients::PatientsView core revision nav record=Signal::from(record) scope=patients::Scope::Crew /> }
                .into_any(),
        )],
        ("med.stations", _) => vec![(
            0,
            view! { <patients::PatientsView core revision nav record=Signal::from(record) /> }
                .into_any(),
        )],
        // In the incident command's views: the treatment places beside the map, the staff
        // requests above the Aufträge, and the transport board.
        // [impl->dsn~command-lage~1]
        // [impl->dsn~command-treatment-places~2]
        ("command.lead", "map") => {
            crate::shared::situation::map_asks();
            vec![(
                30,
                view! { <places::PlacesAtGlance core revision /> }.into_any(),
            )]
        }
        // [impl->dsn~reports~5]
        ("command.lead", "dispatch") => {
            vec![(
                30,
                view! { <staffing::StaffRequestsBoard core revision /> }.into_any(),
            )]
        }
        // [impl->dsn~hospital-list~2]
        // The hospital list is kept with the units, in its own tab (place 40).
        ("command.prepare", "units") => {
            vec![(
                40,
                view! { <transports::HospitalsSetup core revision /> }.into_any(),
            )]
        }
        // [impl->dsn~page-tabs~6]
        ("command.lead", "transports") => transports::transport_sections(core, revision),
        // [impl->dsn~profile-page~2]
        // The triage aid of this device, for those who triage (PAT-11, ADR-0100).
        ("person.profile", "profile") if crate::core::granted(core, ordo_med_patients::COMPARTMENT) => {
            vec![(
                30,
                view! {
                    <section class="card profile-part" aria-labelledby="profile-triage-title">
                        <h2 id="profile-triage-title">{text::profile_triage()}</h2>
                        <patients::TriageAid id="profile-triage-algorithm" />
                    </section>
                }
                .into_any(),
            )]
        }
        _ => Vec::new(),
    }
}
