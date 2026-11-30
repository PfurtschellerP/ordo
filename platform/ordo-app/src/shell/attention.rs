//! The bell in the header as the app's notification centre (TASK-3, UX-19, ADR-0107): what
//! needs the person's attention, gathered from every package of the registry and from the
//! app's own parts.
//!
//! Two kinds of notices: *conditions* last while their cause does and leave by themselves
//! (a transport waits for a unit); *messages* happen once and stay until read (a patient
//! was taken over). Every notice has a severity, said by shape, colour and word.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use leptos::prelude::*;

use crate::core::{self, Handle};
use crate::shell::nav::Route;
use crate::text;

// [impl->dsn~notification-centre~2]
/// How urgent a notice is, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Needs someone now (a transport *Sofort* without a unit).
    Urgent,
    /// Needs someone soon (a follow-up due, an Auftrag without a unit).
    Attention,
    /// Worth knowing (a patient was taken over).
    Info,
}

impl Severity {
    fn key(self) -> &'static str {
        match self {
            Self::Urgent => "urgent",
            Self::Attention => "attention",
            Self::Info => "info",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Urgent => text::severity_urgent(),
            Self::Attention => text::severity_attention(),
            Self::Info => text::severity_info(),
        }
    }
}

// [impl->dsn~notification-centre~2]
/// One notice: a stable ID (a message is read once per ID), its severity, what it says,
/// when it happened, and where it is dealt with.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub id: String,
    pub severity: Severity,
    pub title: String,
    /// When it happened (wall clock, ms), for messages.
    pub at: Option<u64>,
    pub route: Option<Route>,
}

impl Notice {
    pub fn new(id: impl Into<String>, severity: Severity, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            severity,
            title: title.into(),
            at: None,
            route: None,
        }
    }

    #[must_use]
    pub fn at(mut self, at: u64) -> Self {
        self.at = Some(at);
        self
    }

    #[must_use]
    pub fn to(mut self, route: Route) -> Self {
        self.route = Some(route);
        self
    }
}

/// What the app's own parts tell on this device (a role changed, an upload failed), for
/// this page's life.
#[derive(Clone, Copy)]
struct Local(RwSignal<Vec<Notice>>);

/// Gives the page the list [`notify`] adds to; called once for the workspace.
pub fn provide() {
    provide_context(Local(RwSignal::new(Vec::new())));
}

// [impl->dsn~notification-centre~2]
/// Tells the person something that happened on this device, as a message of the bell.
pub fn notify(notice: Notice) {
    if let Some(Local(list)) = use_context::<Local>() {
        list.update(|l| {
            if !l.iter().any(|n| n.id == notice.id) {
                l.push(notice);
            }
        });
    }
}

thread_local! {
    /// The urgent notices shown at the page's edge already, once each per page.
    static SHOWN: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

/// Where this device keeps what was read, per incident.
fn read_key(incident: &str) -> String {
    format!("ordo.attention.read.{incident}")
}

/// Since when this device tells messages of an incident: older ones count as read, so a
/// new device does not start with the incident's whole past.
fn since_key(incident: &str) -> String {
    format!("ordo.attention.since.{incident}")
}

fn read_ids(incident: &str) -> BTreeSet<String> {
    core::preference(&read_key(incident))
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn mark_read(incident: &str, ids: impl IntoIterator<Item = String>) {
    let mut read = read_ids(incident);
    read.extend(ids);
    // Kept short: the newest IDs are what matters (ULIDs and times sort by age).
    while read.len() > 500 {
        let Some(first) = read.iter().next().cloned() else {
            break;
        };
        read.remove(&first);
    }
    if let Ok(json) = serde_json::to_string(&read) {
        core::set_preference(&read_key(incident), Some(&json));
    }
}

/// Where this device keeps the conditions put off for later, per incident: ID and until when.
fn snoozed_key(incident: &str) -> String {
    format!("ordo.attention.snoozed.{incident}")
}

/// How long *Später* puts a condition off (ADR-0118).
const SNOOZE_MS: u64 = 10 * 60_000;

fn snoozed_ids(incident: &str) -> BTreeMap<String, u64> {
    core::preference(&snoozed_key(incident))
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Puts the conditions `ids` off until `until` (`None`: shows them again now); what has
/// run out is dropped.
fn snooze(incident: &str, ids: impl IntoIterator<Item = String>, until: Option<u64>) {
    let now = core::now_ms();
    let mut snoozed = snoozed_ids(incident);
    snoozed.retain(|_, u| *u > now);
    for id in ids {
        match until {
            Some(u) => {
                snoozed.insert(id, u);
            }
            None => {
                snoozed.remove(&id);
            }
        }
    }
    let json = serde_json::to_string(&snoozed).ok();
    core::set_preference(
        &snoozed_key(incident),
        json.as_deref().filter(|_| !snoozed.is_empty()),
    );
}

// [impl->dsn~notification-centre~2]
/// The conditions to show now, and those put off with until when (ADR-0118).
fn split_snoozed(
    conditions: Vec<Notice>,
    snoozed: &BTreeMap<String, u64>,
    now: u64,
) -> (Vec<Notice>, Vec<(Notice, u64)>) {
    let mut shown = Vec::new();
    let mut later = Vec::new();
    for n in conditions {
        match snoozed.get(&n.id) {
            Some(until) if *until > now => later.push((n, *until)),
            _ => shown.push(n),
        }
    }
    (shown, later)
}

fn since(incident: &str) -> u64 {
    if let Some(at) = core::preference(&since_key(incident)).and_then(|s| s.parse().ok()) {
        return at;
    }
    let now = core::now_ms();
    core::set_preference(&since_key(incident), Some(&now.to_string()));
    now
}

/// Conditions and messages as the bell shows them, and the IDs of the unread messages.
#[derive(Clone, Default, PartialEq)]
struct Gathered {
    conditions: Vec<Notice>,
    messages: Vec<(Notice, bool)>,
    /// Conditions put off on this device, with until when; not counted.
    later: Vec<(Notice, u64)>,
}

impl Gathered {
    fn unread(&self) -> usize {
        self.messages.iter().filter(|(_, read)| !read).count()
    }

    fn count(&self) -> usize {
        self.conditions.len() + self.unread()
    }
}

// [impl->dsn~notification-centre~2]
/// Every package's conditions and messages, the app's own messages, with what this device
/// has read; the conditions most urgent first, the messages newest first.
fn gather(
    core: Handle,
    local: &[Notice],
    read: &BTreeSet<String>,
    snoozed: &BTreeMap<String, u64>,
    now: u64,
) -> Gathered {
    let Some(incident) = core.with_value(|c| c.incident.as_ref().map(ToString::to_string)) else {
        return Gathered::default();
    };
    let since = since(&incident);
    let mut conditions: Vec<Notice> = crate::shell::registry::PACKAGES
        .iter()
        .flat_map(|p| (p.conditions)(core))
        .collect();
    conditions.sort_by_key(|n| n.severity);
    let (conditions, later) = split_snoozed(conditions, snoozed, now);
    let mut messages: Vec<(Notice, bool)> = crate::shell::registry::PACKAGES
        .iter()
        .flat_map(|p| (p.messages)(core))
        .chain(local.iter().cloned())
        .map(|n| {
            let old = n.at.is_some_and(|at| at < since);
            let seen = old || read.contains(&n.id);
            (n, seen)
        })
        .collect();
    messages.sort_by_key(|(n, _)| std::cmp::Reverse(n.at));
    // A message stays until read, then leaves (the concept's "Neu until read").
    messages.retain(|(_, seen)| !seen);
    Gathered {
        conditions,
        messages,
        later,
    }
}

// [impl->dsn~tasks~9]
// [impl->dsn~package-registry~1]
// [impl->dsn~notification-centre~2]
/// The bell in the header (TASK-3, UX-19), for everyone in an incident, on every page: *Jetzt*,
/// what needs attention now, and *Neu*, what happened and is not read yet, each item linking
/// to where it is dealt with. The number is text, never colour alone; each item's severity
/// is a shape with its word. Urgent notices also show at the page's edge once.
#[component]
pub fn AttentionBell(
    core: Handle,
    revision: RwSignal<u64>,
    /// Called before opening, to close the other header menus.
    on_open: Callback<()>,
) -> impl IntoView {
    let in_incident = Memo::new(move |_| {
        revision.track();
        core.with_value(|c| c.incident.is_some())
    });
    let incident = move || core.with_value(|c| c.incident.as_ref().map(ToString::to_string));
    let local = use_context::<Local>().map(|l| l.0);
    // What was read, as this device keeps it; changed here, so the list follows at once.
    let read = RwSignal::new(BTreeSet::<String>::new());
    Effect::new(move || {
        revision.track();
        if let Some(i) = incident() {
            read.set(read_ids(&i));
        }
    });
    // [impl->dsn~notification-centre~2]
    // What was put off, as this device keeps it; a condition comes back when its time is up
    // (checked every 30 seconds).
    let snoozed = RwSignal::new(BTreeMap::<String, u64>::new());
    Effect::new(move || {
        revision.track();
        if let Some(i) = incident() {
            snoozed.set(snoozed_ids(&i));
        }
    });
    let now = RwSignal::new(core::now_ms());
    if let Ok(tick) = set_interval_with_handle(
        move || now.set(core::now_ms()),
        std::time::Duration::from_secs(30),
    ) {
        on_cleanup(move || tick.clear());
    }
    let gathered = Memo::new(move |_| {
        revision.track();
        let local = local.map(|l| l.get()).unwrap_or_default();
        let now = now.get();
        read.with(|r| snoozed.with(|z| gather(core, &local, r, z, now)))
    });
    // [impl->dsn~notification-centre~2]
    // A change of the person's roles in this incident is a message of its own; not their
    // first arrival with the incident's roster.
    Effect::new(move |before: Option<Option<BTreeSet<String>>>| {
        revision.track();
        let me = core.with_value(|c| c.replica.user().clone());
        let now = core.with_value(|c| {
            c.incident_info()
                .map(|i| i.roster.get(&me).cloned().unwrap_or_default())
        });
        if let (Some(Some(was)), Some(roles)) = (&before, &now)
            && was != roles
        {
            let at = core::now_ms();
            notify(
                Notice::new(
                    format!("roles:{at}"),
                    Severity::Info,
                    text::roles_changed(crate::shell::views::my_roles(core)),
                )
                .at(at),
            );
        }
        now
    });
    let open = RwSignal::new(false);
    let mark_all = move |_| {
        if let Some(i) = incident() {
            let ids: Vec<String> =
                gathered.with(|g| g.messages.iter().map(|(n, _)| n.id.clone()).collect());
            mark_read(&i, ids);
            read.set(read_ids(&i));
        }
    };
    let item = move |n: Notice, unread: Option<bool>| {
        let id = n.id.clone();
        // A message is cleared on its own with ✕, read.
        let dismiss = unread.map(|_| {
            let (id, title) = (n.id.clone(), n.title.clone());
            let label = text::attention_dismiss_label(&title);
            view! {
                <button type="button" class="button button--small icon-button notice-item__dismiss"
                    aria-label=label.clone() data-tip=label
                    on:click=move |_| {
                        if let Some(i) = incident() {
                            mark_read(&i, [id.clone()]);
                            read.set(read_ids(&i));
                        }
                    }>
                    <crate::shell::ui::Icon name="x" />
                </button>
            }
        });
        // [impl->dsn~notification-centre~2]
        // A condition is put off for ten minutes on this device with *Später* (ADR-0118).
        let later = unread.is_none().then(|| {
            let (id, title) = (n.id.clone(), n.title.clone());
            let label = text::attention_snooze_label(&title);
            view! {
                <button type="button" class="button button--small icon-button notice-item__dismiss"
                    aria-label=label.clone() data-tip=label
                    on:click=move |_| {
                        if let Some(i) = incident() {
                            snooze(&i, [id.clone()], Some(core::now_ms() + SNOOZE_MS));
                            snoozed.set(snoozed_ids(&i));
                        }
                    }>
                    <crate::shell::ui::Icon name="clock" />
                    <span class="icon-button__word" aria-hidden="true">{text::attention_snooze()}</span>
                </button>
            }
        });
        let follow = n.route.clone().map(crate::shell::views::follow_route);
        let on_click = move |ev: leptos::ev::MouseEvent| {
            if let Some(i) = incident() {
                mark_read(&i, [id.clone()]);
                read.set(read_ids(&i));
            }
            open.set(false);
            if let Some(follow) = &follow {
                follow(ev);
            }
        };
        // Messages are in time order with day marks, so their time is enough; a condition
        // stands on its own and shows day and time (ADR-0114).
        let when = n.at.map(|at| {
            if unread.is_some() {
                core::clock(at)
            } else {
                core::moment(at)
            }
        });
        let title = n.at.map(core::date_time);
        view! {
            <li class="notice-item" class:notice-item--unread=unread == Some(true) data-severity=n.severity.key()>
                <span class=format!("severity severity--{}", n.severity.key()) role="img" aria-label=n.severity.word()></span>
                {match n.route {
                    Some(route) => view! { <a href=route.to_path() on:click=on_click>{n.title}</a> }.into_any(),
                    None => view! { <span>{n.title}</span> }.into_any(),
                }}
                {when.map(|w| view! { <span class="notice-item__when" title=title>{w}</span> })}
                {dismiss}
                {later}
            </li>
        }
    };
    view! {
        <Show when=move || in_incident.get()>
            <crate::shell::ui::Disclosure id="attention" open class="attention"
                button_class="attention__button" panel_class="attention__panel"
                on_open=Some(on_open)
                label=Some(Signal::derive(move || text::attention_label(gathered.with(Gathered::count))))
                button=Box::new(move || view! {
                    <crate::shell::ui::Icon name="bell" />
                    {move || {
                        let n = gathered.with(Gathered::count);
                        (n > 0).then(|| view! { <span class="attention__count" aria-hidden="true">{n}</span> })
                    }}
                }.into_any())>
                <div class="attention__head">
                    <h2 class="launcher__title">{text::attention()}</h2>
                    <Show when=move || gathered.with(|g| g.unread() > 0)>
                        <button id="attention-read" type="button" class="button button--small" on:click=mark_all>
                            {text::attention_all_read()}
                        </button>
                    </Show>
                </div>
                {move || {
                    let g = gathered.get();
                    // [impl->dsn~notification-centre~2]
                    // What was put off, in one line with the way to show it again now.
                    let put_off = (!g.later.is_empty()).then(|| {
                        let until = g.later.iter().map(|(_, u)| *u).max().unwrap_or_default();
                        let ids: Vec<String> = g.later.iter().map(|(n, _)| n.id.clone()).collect();
                        view! {
                            <p class="hint attention__later">
                                {text::attention_snoozed(g.later.len(), core::moment(until))} " "
                                <button id="attention-unsnooze" type="button" class="button button--small button--quiet"
                                    on:click=move |_| {
                                        if let Some(i) = incident() {
                                            snooze(&i, ids.clone(), None);
                                            snoozed.set(snoozed_ids(&i));
                                        }
                                    }>
                                    {text::attention_unsnooze()}
                                </button>
                            </p>
                        }
                    });
                    if g.conditions.is_empty() && g.messages.is_empty() {
                        if let Some(put_off) = put_off {
                            return view! { <p>{text::attention_none()}</p> {put_off} }.into_any();
                        }
                        return view! { <p>{text::attention_none()}</p> }.into_any();
                    }
                    view! {
                        {(!g.conditions.is_empty()).then(|| view! {
                            <h3 class="attention__scope">{text::attention_now()}</h3>
                            <p class="hint attention__hint">{text::attention_now_hint()}</p>
                            <ul class="attention__list">
                                {g.conditions.into_iter().map(|n| item(n, None)).collect_view()}
                            </ul>
                        })}
                        {put_off}
                        {(!g.messages.is_empty()).then(|| view! {
                            <h3 class="attention__scope">{text::attention_new()}</h3>
                            <ul class="attention__list attention__list--messages">
                                {{
                                    let now = core::now_ms();
                                    core::with_day_marks(g.messages, |(n, _)| n.at.unwrap_or(now))
                                        .into_iter()
                                        .map(|(mark, (n, seen))| view! {
                                            {mark.map(|m| view! { <crate::shell::ui::DayMark at=m /> })}
                                            {item(n, Some(!seen))}
                                        })
                                        .collect_view()
                                }}
                            </ul>
                        })}
                    }
                    .into_any()
                }}
            </crate::shell::ui::Disclosure>
            <UrgentEdge gathered />
        </Show>
    }
}

/// Where the device keeps whether urgent notices also sound and vibrate.
pub const ALERT_KEY: &str = "ordo.alert";

// [impl->dsn~notification-centre~2]
/// An urgent notice, new on this page, also shows at the page's edge for a while, announced
/// to screen readers; where chosen under *Dieses Gerät*, with a sound and a vibration.
#[component]
fn UrgentEdge(gathered: Memo<Gathered>) -> impl IntoView {
    let shown = RwSignal::new(None::<Notice>);
    Effect::new(move || {
        let urgent: Vec<Notice> = gathered.with(|g| {
            g.conditions
                .iter()
                .chain(g.messages.iter().filter(|(_, seen)| !seen).map(|(n, _)| n))
                .filter(|n| n.severity == Severity::Urgent)
                .cloned()
                .collect()
        });
        let new = urgent
            .into_iter()
            .find(|n| SHOWN.with_borrow_mut(|s| s.insert(n.id.clone())));
        if let Some(n) = new {
            shown.set(Some(n));
            if core::preference(ALERT_KEY).as_deref() == Some("on") {
                alert();
            }
            set_timeout(move || shown.set(None), std::time::Duration::from_secs(8));
        }
    });
    view! {
        <div class="urgent-edge" role="alert">
            {move || shown.get().map(|n| view! {
                <p class="urgent-edge__notice">
                    <span class="severity severity--urgent" role="img" aria-label=Severity::Urgent.word()></span>
                    {match n.route {
                        Some(route) => {
                            let follow = crate::shell::views::follow_route(route.clone());
                            view! { <a href=route.to_path() on:click=move |ev| { shown.set(None); follow(ev) }>{n.title}</a> }.into_any()
                        }
                        None => view! { <span>{n.title}</span> }.into_any(),
                    }}
                    <button type="button" class="button button--small icon-button" aria-label=text::close() data-tip=text::close()
                        on:click=move |_| shown.set(None)>
                        <crate::shell::ui::Icon name="x" />
                    </button>
                </p>
            })}
        </div>
    }
}

/// A short tone and a vibration, where the device has them.
fn alert() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let _ = window.navigator().vibrate_with_duration(300);
    if let Ok(audio) = web_sys::AudioContext::new()
        && let Ok(tone) = audio.create_oscillator()
    {
        tone.frequency().set_value(880.0);
        let _ = tone.connect_with_audio_node(&audio.destination());
        let _ = tone.start();
        let _ = tone.stop_with_when(audio.current_time() + 0.4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // [utest->dsn~notification-centre~2]
    #[test]
    fn the_most_urgent_come_first_and_a_count_holds_conditions_and_unread_messages() {
        assert!(Severity::Urgent < Severity::Attention && Severity::Attention < Severity::Info);
        let g = Gathered {
            conditions: vec![Notice::new("a", Severity::Attention, "A")],
            messages: vec![
                (Notice::new("b", Severity::Info, "B"), false),
                (Notice::new("c", Severity::Info, "C"), true),
            ],
            later: vec![(Notice::new("d", Severity::Urgent, "D"), 5)],
        };
        assert_eq!(g.unread(), 1);
        assert_eq!(
            g.count(),
            2,
            "a read message and a condition put off do not count"
        );
    }

    // [utest->dsn~notification-centre~2]
    #[test]
    fn a_condition_put_off_comes_back_when_its_time_is_up() {
        let conditions = || {
            vec![
                Notice::new("a", Severity::Urgent, "A"),
                Notice::new("b", Severity::Attention, "B"),
            ]
        };
        let snoozed = BTreeMap::from([("a".to_owned(), 100)]);
        let (shown, later) = split_snoozed(conditions(), &snoozed, 50);
        assert_eq!(
            shown.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
            ["b"]
        );
        assert_eq!(later.len(), 1);
        assert_eq!(later[0].1, 100, "with until when");
        let (shown, later) = split_snoozed(conditions(), &snoozed, 100);
        assert_eq!(shown.len(), 2, "back once the time is up");
        assert!(later.is_empty());
    }
}
