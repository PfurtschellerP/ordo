//! The app's package registry (ADR-0010, ADR-0011): every service package, and the shared
//! modules and the administration alike, describe themselves in one [`Package`]. The shell
//! builds the launcher, the navigation and each view's page from them and names no package
//! anywhere else. A new package adds its entry to [`PACKAGES`] and changes no shared file.

use leptos::prelude::*;

use crate::core::Handle;
use crate::shell::nav::Workspace;
use crate::shell::views::Nav;

/// What a section of a page gets: the device's state, the navigation and the record in the
/// URL, if any (e.g. a patient's tag).
#[derive(Clone, Copy)]
pub struct PageArgs {
    pub core: Handle,
    pub revision: RwSignal<u64>,
    pub nav: Nav,
    pub record: Memo<Option<String>>,
}

/// One part of a page: its place (lower first) and its view. Several packages may add to
/// the same page, e.g. the staff requests of the Med package above the shared Aufträge.
pub type Section = (u8, AnyView);

// [impl->dsn~package-registry~1]
/// One package as the app shows it.
pub struct Package {
    /// Its workspaces, in launcher order.
    pub workspaces: &'static [Workspace],
    /// Gives the workspace what the package keeps across views (e.g. unsaved drafts).
    pub provide: fn(),
    /// Its sections of the page of `view` in `workspace` (any package's).
    pub sections: fn(&PageArgs, &str, &str) -> Vec<Section>,
    /// What needs the person's attention now, for the bell (ADR-0107): conditions, which leave
    /// by themselves once dealt with.
    pub conditions: fn(Handle) -> Vec<crate::shell::attention::Notice>,
    /// What happened once and the person should know, for the bell until read (ADR-0107).
    pub messages: fn(Handle) -> Vec<crate::shell::attention::Notice>,
    /// Its entries in the command palette.
    pub palette: crate::shell::palette::PalettePart,
    /// Its events in the incident log.
    pub log: crate::shared::log::LogPart,
    /// Its building blocks in the component gallery (ADR-0094).
    pub gallery: &'static [crate::shell::gallery::Part],
    /// Its kinds of Einsatzmittel in the list of *Vorbereitung – Einsatzmittel* (ADR-0105),
    /// e.g. the Med package's UHS.
    pub resource_kinds: &'static [ResourceKind],
}

// [impl->dsn~resource-kinds~1]
/// A kind of Einsatzmittel a package adds to the shared list (ADR-0105): its word,
/// how many there are, its items and the form that adds one. The shared module names no
/// package; the list asks the registry.
pub struct ResourceKind {
    /// Stable key, e.g. `aid_station`.
    pub key: &'static str,
    /// Its word, for the filter and the choice of the kind, e.g. "UHS".
    pub label: crate::shell::nav::Label,
    /// How many there are now.
    pub count: fn(Handle) -> usize,
    /// Its items as `li` elements of the list, shown while `shown`, and the dialogs they
    /// open, put after the list.
    pub items: KindItems,
    /// The form that adds one, in the "+" dialog.
    pub create: fn(Handle, RwSignal<u64>) -> AnyView,
}

/// A kind's items and dialogs: from the device, its revision, whether the person may edit,
/// and whether the filter shows the kind.
pub type KindItems = fn(Handle, RwSignal<u64>, Memo<bool>, Signal<bool>) -> (AnyView, AnyView);

/// Every package's kinds of Einsatzmittel, in package order.
pub fn resource_kinds() -> Vec<&'static ResourceKind> {
    PACKAGES
        .iter()
        .flat_map(|p| p.resource_kinds.iter())
        .collect()
}

/// The packages the app is built with: the one place that names them. Their order is the
/// launcher's.
pub const PACKAGES: &[&Package] = &[
    &crate::med::PACKAGE,
    &crate::shared::PACKAGE,
    &crate::admin::PACKAGE,
];

/// Gives the workspace what every package keeps across views.
pub fn provide() {
    for package in PACKAGES {
        (package.provide)();
    }
}

/// The page of `view` in `workspace`: every package's sections, in their places.
pub fn page(args: &PageArgs, workspace: &str, view: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = PACKAGES
        .iter()
        .flat_map(|p| (p.sections)(args, workspace, view))
        .collect();
    sections.sort_by_key(|(place, _)| *place);
    sections
}

// [impl->dsn~page-tabs~7]
/// The tab of `tabs` a section at `place` belongs to: the last one starting at or before.
pub fn tab_of(tabs: &[crate::shell::nav::PageTab], place: u8) -> Option<&'static str> {
    tabs.iter()
        .take_while(|t| t.from <= place)
        .last()
        .or(tabs.first())
        .map(|t| t.key)
}
