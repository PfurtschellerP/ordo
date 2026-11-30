//! The bell in the header as the app's notification centre (TASK-3, UX-19, ADR-0107): what
//! needs the person's attention, gathered from every package of the registry and from the
//! app's own parts.
//!
//! Two kinds of notices: *conditions* last while their cause does and leave by themselves
//! (a transport waits for a unit); *messages* happen once and stay until read (a patient
//! was taken over). Every notice has a severity, said by shape, colour and word.

use std::cell::RefCell;
use std::collections::BTreeSet;

use leptos::prelude::*;

use crate::core::{self, Handle};
use crate::shell::nav::Route;
use crate::text;

// [impl->dsn~notification-centre~1]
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

// [impl->dsn~notification-centre~1]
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

// [impl->dsn~notification-centre~1]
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
}

impl Gathered {
    fn unread(&self) -> usize {
        self.messages.iter().filter(|(_, read)| !read).count()
    }

    fn count(&self) -> usize {
        self.conditions.len() + self.unread()
    }
}

// [impl->dsn~notification-centre~1]
/// Every package's conditions and messages, the app's own messages, with what this device
/// has read; the conditions most urgent first, the messages newest first.
fn gather(core: Handle, local: &[Notice], read: &BTreeSet<String>) -> Gathered {
    let Some(incident) = core.with_value(|c| c.incident.as_ref().map(ToString::to_string)) else {
        return Gathered::default();
    };
    let since = since(&incident);
    let mut conditions: Vec<Notice> = crate::shell::registry::PACKAGES
        .iter()
        .flat_map(|p| (p.conditions)(core))
        .collect();
    conditions.sort_by_key(|n| n.severity);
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
    }
}

// [impl->dsn~tasks~9]
// [impl->dsn~package-registry~1]
// [impl->dsn~notification-centre~1]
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
    let gathered = Memo::new(move |_| {
        revision.track();
        let local = local.map(|l| l.get()).unwrap_or_default();
        read.with(|r| gather(core, &local, r))
    });
    // [impl->dsn~notification-centre~1]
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
                    if g.conditions.is_empty() && g.messages.is_empty() {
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

// [impl->dsn~notification-centre~1]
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

    // [utest->dsn~notification-centre~1]
    #[test]
    fn the_most_urgent_come_first_and_a_count_holds_conditions_and_unread_messages() {
        assert!(Severity::Urgent < Severity::Attention && Severity::Attention < Severity::Info);
        let g = Gathered {
            conditions: vec![Notice::new("a", Severity::Attention, "A")],
            messages: vec![
                (Notice::new("b", Severity::Info, "B"), false),
                (Notice::new("c", Severity::Info, "C"), true),
            ],
        };
        assert_eq!(g.unread(), 1);
        assert_eq!(g.count(), 2, "a read message does not count");
    }
}
