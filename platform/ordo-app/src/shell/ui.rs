//! Shared UI building blocks (architecture 8.6.2: own components after the WAI-ARIA
//! Authoring Practices). Views compose these instead of building each control again.

use std::collections::BTreeSet;

use leptos::prelude::*;

use crate::shell::views::focus;

/// The icons the app ships (Lucide, `design/assets/icons/lucide`, ISC), and the SVG of each
/// by name.
macro_rules! icons {
    ($($name:literal),* $(,)?) => {
        /// Every icon's name, for the component gallery.
        pub const ICONS: &[&str] = &[$($name),*];

        /// The SVG of an icon, by name.
        fn svg(name: &str) -> &'static str {
            match name {
                $($name => include_str!(concat!("../../../../design/assets/icons/lucide/", $name, ".svg")),)*
                _ => "",
            }
        }
    };
}

icons!(
    "ambulance",
    "app-window",
    "arrow-right-left",
    "ban",
    "bell",
    "camera",
    "chart-column",
    "chevron-right",
    "circle-check",
    "clipboard-list",
    "clock",
    "contrast",
    "cloud-check",
    "cloud-off",
    "cloud-upload",
    "crosshair",
    "ellipsis",
    "file-down",
    "flag",
    "hospital",
    "id-card",
    "info",
    "keyboard",
    "key-round",
    "layout-grid",
    "log-in",
    "log-out",
    "map",
    "map-pin",
    "moon",
    "mouse-pointer-2",
    "network",
    "notebook-text",
    "pencil",
    "pentagon",
    "plus",
    "qr-code",
    "refresh-cw",
    "scan-line",
    "search",
    "spline",
    "sun",
    "sun-moon",
    "tablet-smartphone",
    "tent",
    "trash-2",
    "triangle-alert",
    "truck",
    "undo-2",
    "upload",
    "user",
    "users",
    "x",
    "zap",
);

// [impl->dsn~compact-navigation~4]
/// A decorative icon: the text next to it carries the meaning (never an icon alone).
#[component]
pub fn Icon(name: &'static str) -> impl IntoView {
    view! { <span class="icon" aria-hidden="true" inner_html=svg(name)></span> }
}

// [impl->dsn~icon-rules~1]
/// Places every tooltip (`data-tip`) where it has room (feedback of 2026-11-28): above its
/// item, or below where the screen or the scrolling area around it leaves no room above;
/// growing to the left, or to the right where the left has no room. Decided as the
/// pointer comes over an item or the keyboard focus reaches it; called once for the app.
pub fn place_tooltips() {
    use wasm_bindgen::JsCast;
    let place = |ev: &web_sys::Event| {
        let Some(item) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|e| e.closest("[data-tip]").ok().flatten())
        else {
            return;
        };
        let tip = item.get_attribute("data-tip").unwrap_or_default();
        let r = item.get_bounding_client_rect();
        // The area the tooltip must stay in: the nearest ancestor that clips, else the screen.
        let mut top = 0.0;
        let mut left = 0.0;
        let mut parent = item.parent_element();
        while let Some(p) = parent {
            if let Some(style) =
                web_sys::window().and_then(|w| w.get_computed_style(&p).ok().flatten())
            {
                let clips = |v: String| v != "visible" && !v.is_empty();
                if clips(style.get_property_value("overflow-x").unwrap_or_default())
                    || clips(style.get_property_value("overflow-y").unwrap_or_default())
                {
                    let b = p.get_bounding_client_rect();
                    top = b.top();
                    left = b.left();
                    break;
                }
            }
            parent = p.parent_element();
        }
        // About the tooltip's size: one line of small text with its padding.
        let (height, width) = (36.0, 16.0 + 7.5 * tip.chars().count() as f64);
        let below = r.top() - height < top;
        let start = r.right() - width < left;
        let _ = if below {
            item.set_attribute("data-tip-below", "")
        } else {
            item.remove_attribute("data-tip-below")
        };
        let _ = if start {
            item.set_attribute("data-tip-start", "")
        } else {
            item.remove_attribute("data-tip-start")
        };
    };
    let over = window_event_listener(leptos::ev::pointerover, move |ev| place(&ev));
    let focus = window_event_listener(leptos::ev::focusin, move |ev| place(&ev));
    // For the app's whole life.
    std::mem::forget((over, focus));
}

// [impl->dsn~icon-rules~1]
/// A button for an action repeated on many items (the icon rules): its icon, a short word
/// where its container is wide enough, and the action with the item as accessible name and
/// as a tooltip on hover and keyboard focus.
#[component]
pub fn IconButton(
    icon: &'static str,
    /// The short word, e.g. "Bearbeiten".
    word: &'static str,
    /// The action with its item, e.g. "Bearbeiten: RTW 83/1".
    #[prop(into)]
    label: String,
    #[prop(optional)] quiet: bool,
    /// For a button that shows and hides something.
    #[prop(optional, into)]
    expanded: Option<Signal<bool>>,
    /// For a dialog that gives the focus back to it.
    #[prop(optional, into)]
    id: Option<String>,
    on_click: Callback<()>,
) -> impl IntoView {
    view! {
        <button type="button" id=id class="button button--small icon-button" class:button--quiet=quiet
            aria-label=label.clone() data-tip=label
            aria-expanded=move || expanded.map(|e| e.get().to_string())
            on:click=move |_| on_click.run(())>
            <Icon name=icon /><span class="icon-button__word" aria-hidden="true">{word}</span>
        </button>
    }
}

/// A removal that can be undone: what was removed, and how to put it back (a correcting
/// event; events are never deleted).
#[derive(Clone)]
pub struct Undo {
    pub message: String,
    /// Not a `Callback`: that would belong to the row that offered it, which a list drops
    /// as soon as the removal shows.
    pub run: std::sync::Arc<dyn Fn() + Send + Sync>,
}

/// The app's one undo offer, shown at the bottom of the page.
#[derive(Clone, Copy)]
pub struct UndoSlot(pub RwSignal<Option<Undo>>);

thread_local! {
    /// The shown undo bar's offer: click handlers run outside the component tree, where
    /// no context is found.
    static UNDO: std::cell::Cell<Option<UndoSlot>> = const { std::cell::Cell::new(None) };
}

// [impl->dsn~icon-rules~1]
/// Offers to undo a removal made by an icon button, instead of asking first.
pub fn offer_undo(message: String, run: impl Fn() + Send + Sync + 'static) {
    if let Some(slot) = UNDO.get() {
        let _ = slot.0.try_set(Some(Undo {
            message,
            run: std::sync::Arc::new(run),
        }));
    }
}

// [impl->dsn~icon-rules~1]
/// "RTW 83/1 entfernt. Rückgängig": until it is used, closed, or the next removal; announced
/// politely to screen readers.
#[component]
pub fn UndoBar(offer: UndoSlot) -> impl IntoView {
    UNDO.set(Some(offer));
    on_cleanup(|| UNDO.set(None));
    // It never stays over the page: it goes after ten seconds, or with the next press
    // anywhere else (each new offer starts its own ten seconds).
    let shown = StoredValue::new(0u64);
    Effect::new(move || {
        if offer.0.with(Option::is_some) {
            let mine = shown.get_value() + 1;
            shown.set_value(mine);
            set_timeout(
                move || {
                    if shown.try_get_value() == Some(mine) {
                        let _ = offer.0.try_set(None);
                    }
                },
                std::time::Duration::from_secs(10),
            );
        }
    });
    let outside = window_event_listener(leptos::ev::pointerdown, move |ev| {
        let inside = ev
            .target()
            .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
            .and_then(|e| e.closest(".undo-bar").ok().flatten())
            .is_some();
        if !inside && offer.0.with_untracked(Option::is_some) {
            offer.0.set(None);
        }
    });
    on_cleanup(move || outside.remove());
    view! {
        <div class="undo-bar" role="status">
            {move || offer.0.get().map(|undo| {
                let run = undo.run.clone();
                view! {
                    <div class="undo-bar__inner">
                        <span>{undo.message.clone()}</span>
                        <button type="button" class="button button--small" id="undo"
                            on:click=move |_| { run(); offer.0.set(None); }>
                            <Icon name="undo-2" />{crate::text::undo()}
                        </button>
                        <button type="button" class="button button--small button--icon"
                            aria-label=crate::text::close_label(&undo.message)
                            on:click=move |_| offer.0.set(None)>
                            <Icon name="x" />
                        </button>
                    </div>
                }
            })}
        </div>
    }
}

/// A disclosure button (WAI-ARIA APG): shows and hides the panel `controls`.
#[component]
pub fn DisclosureButton(
    #[prop(into)] id: String,
    #[prop(into)] controls: String,
    open: RwSignal<bool>,
    #[prop(into)] class: String,
    /// Called before opening, e.g. to close other menus.
    #[prop(default = None)]
    on_open: Option<Callback<()>>,
    /// Accessible name when the visible content is not enough.
    #[prop(default = None)]
    label: Option<Signal<String>>,
    children: Children,
) -> impl IntoView {
    // [impl->dsn~icon-rules~1]
    // An icon button's name is its tooltip too.
    let tip = class.split_whitespace().any(|c| c == "icon-button");
    view! {
        <button
            id=id
            type="button"
            class=class
            aria-expanded=move || open.get().to_string()
            aria-controls=controls
            aria-label=move || label.map(|l| l.get())
            data-tip=move || label.filter(|_| tip).map(|l| l.get())
            on:click=move |_| {
                if !open.get_untracked()
                    && let Some(f) = on_open
                {
                    f.run(());
                }
                open.update(|o| *o = !*o);
            }
        >
            {children()}
        </button>
    }
}

// [impl->dsn~header-layout~5]
/// Closes a menu when the person clicks or taps anywhere outside the elements matching
/// `inside` (its buttons and panel), as menus do elsewhere. The focus stays where the click
/// put it. A click on an element that left the page meanwhile (the panel re-rendered)
/// does not count as outside.
pub fn close_on_click_outside(open: RwSignal<bool>, inside: String) {
    let clicks = window_event_listener(leptos::ev::click, move |ev| {
        if !open.get_untracked() {
            return;
        }
        let Some(target) = ev
            .target()
            .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
        else {
            return;
        };
        if target.is_connected() && matches!(target.closest(&inside), Ok(None)) {
            open.set(false);
        }
    });
    on_cleanup(move || clicks.remove());
}

/// A disclosure: a button and its panel. Escape closes it wherever the focus is and
/// returns the focus to the button. IDs: `{id}-button`, `{id}-panel`.
#[component]
pub fn Disclosure(
    #[prop(into)] id: String,
    open: RwSignal<bool>,
    /// Class of the wrapper; may change with state.
    #[prop(into)]
    class: Signal<String>,
    #[prop(into)] button_class: String,
    #[prop(into)] panel_class: String,
    /// The button's content.
    button: Children,
    #[prop(default = None)] on_open: Option<Callback<()>>,
    #[prop(default = None)] label: Option<Signal<String>>,
    children: Children,
) -> impl IntoView {
    let (button_id, panel_id) = (format!("{id}-button"), format!("{id}-panel"));
    let target = button_id.clone();
    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && open.get_untracked() {
            open.set(false);
            focus(&target);
        }
    });
    on_cleanup(move || keys.remove());
    close_on_click_outside(open, format!("#{button_id}, #{panel_id}"));
    view! {
        <div class=move || class.get()>
            <DisclosureButton id=button_id controls=panel_id.clone() open class=button_class on_open label>
                {button()}
            </DisclosureButton>
            <div id=panel_id class=panel_class hidden=move || !open.get()>
                {children()}
            </div>
        </div>
    }
}

// [impl->dsn~edit-dialog~4]
/// The button that opens a list's [`EditDialog`] for one item: it names the item, says it
/// opens a dialog, and gets the focus back when the dialog closes (its ID is the dialog's
/// `back`).
#[component]
pub fn EditButton(
    #[prop(into)] id: String,
    /// The button's accessible name, with the item, e.g. "Ort und Personal: UHS Eingang".
    #[prop(into)]
    label: String,
    icon: &'static str,
    /// The visible word, e.g. "Ort und Personal".
    word: &'static str,
    /// Only the icon, its name as tooltip (the icon rules): at a card's head, so a long
    /// title wraps and the button keeps its place (feedback of 2026-11-28).
    #[prop(optional)]
    icon_only: bool,
    on_click: Callback<()>,
) -> impl IntoView {
    if icon_only {
        return view! {
            <button id=id type="button" class="button button--small icon-button"
                aria-haspopup="dialog" aria-label=label.clone() data-tip=label on:click=move |_| on_click.run(())>
                <Icon name=icon /><span class="icon-button__word" aria-hidden="true">{word}</span>
            </button>
        }
        .into_any();
    }
    view! {
        <button id=id type="button" class="button button--small button--quiet button--with-icon"
            aria-haspopup="dialog" aria-label=label on:click=move |_| on_click.run(())>
            <Icon name=icon />{word}
        </button>
    }
    .into_any()
}

// [impl->dsn~edit-dialog~4]
/// What an [`EditDialog`] saves before it closes: each part with input typed and not yet
/// saved registers its save, which says whether the dialog may close (its check passed).
#[derive(Clone, Copy)]
pub struct PendingSaves {
    saves: StoredValue<Vec<(u64, Callback<(), bool>)>>,
    next: StoredValue<u64>,
}

impl PendingSaves {
    fn new() -> Self {
        Self {
            saves: StoredValue::new(Vec::new()),
            next: StoredValue::new(0),
        }
    }

    /// Registers `save` with the dialog around the calling component, for as long as that
    /// component lives. Outside an edit dialog it does nothing.
    pub fn register(save: Callback<(), bool>) {
        let Some(pending) = use_context::<Self>() else {
            return;
        };
        let key = pending.next.get_value();
        pending.next.set_value(key + 1);
        pending.saves.update_value(|s| s.push((key, save)));
        on_cleanup(move || {
            pending
                .saves
                .try_update_value(|s| s.retain(|(k, _)| *k != key));
        });
    }

    /// Runs every save; true when all passed.
    fn save_all(self) -> bool {
        let saves = self.saves.get_value();
        saves
            .iter()
            .fold(true, |all, (_, save)| save.run(()) && all)
    }
}

// [impl->dsn~edit-dialog~4]
/// Editing an item of a card list (pattern "edit dialog"): a modal dialog with the item's
/// form, one per list rather than one per card, so the list can update under it (new
/// events, other people's changes) without closing or rebuilding it. Header with the title
/// and a close button stays at the top; the body scrolls below it, in columns on wide
/// screens. There is no "Fertig": a form ends in its own action ("Auftrag anlegen"), and ✕
/// closes (feedback of 2026-11-29). Escape, ✕ or a click on the backdrop closes it, after
/// saving what was typed in an item's parts and not yet saved
/// ([`PendingSaves`]); a failed check keeps it open with its error in view. The focus then
/// returns to `back`. On phones it fills the screen.
#[component]
pub fn EditDialog(
    #[prop(into)] id: String,
    /// Whether it is shown.
    #[prop(into)]
    open: Signal<bool>,
    /// Closes it (the caller forgets the item).
    on_close: Callback<()>,
    /// The dialog's heading, e.g. "UHS Eingang bearbeiten".
    #[prop(into)]
    title: Signal<String>,
    /// The ID of the button that opened it.
    #[prop(into)]
    back: Signal<String>,
    children: Children,
) -> impl IntoView {
    use wasm_bindgen::JsCast;
    let dialog = NodeRef::<leptos::html::Dialog>::new();
    let title_id = format!("{id}-title");
    Effect::new(move |was: Option<bool>| {
        let now = open.get();
        if let Some(d) = dialog.get() {
            if now && !d.open() {
                let _ = d.show_modal();
            } else if !now && d.open() {
                d.close();
            }
            if was == Some(true) && !now {
                focus(&back.get_untracked());
            }
        }
        now
    });
    // Only a press and release both on the backdrop close it: not a click on the
    // scrollbar (inside the box), nor a text selection dragged out of a field.
    let outside = move |ev: &leptos::ev::MouseEvent| {
        let Some(d) = dialog.get_untracked() else {
            return false;
        };
        let d: &web_sys::Element = d.as_ref();
        let target = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        let r = d.get_bounding_client_rect();
        let (x, y) = (f64::from(ev.client_x()), f64::from(ev.client_y()));
        target.is_some_and(|t| t == *d)
            && (x < r.left() || x > r.right() || y < r.top() || y > r.bottom())
    };
    let pressed_outside = StoredValue::new(false);
    let pending = PendingSaves::new();
    // Closing saves first; a part whose check failed keeps the dialog open, its error
    // brought into view once it is shown.
    let done = Callback::new(move |()| {
        if pending.save_all() {
            on_close.run(());
            return;
        }
        set_timeout(
            move || {
                let error = dialog.get_untracked().and_then(|d| {
                    let d: &web_sys::Element = d.as_ref();
                    d.query_selector(".error:not(:empty)").ok().flatten()
                });
                if let Some(e) = error {
                    e.scroll_into_view();
                }
            },
            std::time::Duration::ZERO,
        );
    });
    view! {
        <dialog node_ref=dialog id=format!("{id}-dialog") class="edit-dialog" aria-labelledby=title_id.clone()
            on:cancel=move |ev: leptos::ev::Event| {
                ev.prevent_default();
                done.run(());
            }
            on:close=move |_| {
                if open.get_untracked() {
                    on_close.run(());
                }
            }
            on:pointerdown=move |ev: leptos::ev::PointerEvent| pressed_outside.set_value(outside(&ev))
            on:click=move |ev| {
                if pressed_outside.get_value() && outside(&ev) {
                    done.run(());
                }
                pressed_outside.set_value(false);
            }
        >
            <header class="edit-dialog__header">
                <h2 id=title_id.clone() class="edit-dialog__title">{move || title.get()}</h2>
                <IconButton icon="x" word=crate::text::close() quiet=true label=crate::text::close()
                    on_click=done />
            </header>
            // Its own scope: two dialogs on one page never share what they save.
            <div class="edit-dialog__body">
                <leptos::context::Provider value=pending>{children()}</leptos::context::Provider>
            </div>
        </dialog>
    }
}

// [impl->dsn~record-overview~4]
/// The tabs of a page (WAI-ARIA tabs pattern): one tab per part, the chosen one pressed;
/// arrow keys, Home and End move between them. The parts are [`TabPanel`]s with the same
/// `id` and keys.
#[component]
pub fn TabList(
    #[prop(into)] id: String,
    /// What the tabs are, for screen readers, e.g. "Bereiche der Akte".
    #[prop(into)]
    label: String,
    /// Each tab, in order.
    tabs: Vec<Tab>,
    chosen: RwSignal<&'static str>,
    /// Tabs not offered now (their parts show anyway), skipped by the arrow keys.
    #[prop(optional, into)]
    hidden: Signal<Vec<&'static str>>,
    /// The sections of one item (the patient record), drawn as index tabs on its sheet, so
    /// they never read as a further level of the page's tabs (ADR-0111). They shrink first;
    /// the short labels show only where the full ones still do not fit.
    #[prop(optional)]
    file: bool,
) -> impl IntoView {
    // [impl->dsn~record-overview~4]
    // Whether the full labels fit: measured, not guessed, so it holds in every language.
    let list = NodeRef::<leptos::html::Div>::new();
    let short = RwSignal::new(false);
    if file {
        let needed = StoredValue::new(0);
        let measure = move || {
            let Some(element) = list.get_untracked() else {
                return;
            };
            let element: &web_sys::Element = element.as_ref();
            if !short.get_untracked() {
                needed.set_value(element.scroll_width());
            }
            short.set(element.client_width() < needed.get_value());
        };
        let observer = StoredValue::new_local(
            None::<(
                web_sys::ResizeObserver,
                wasm_bindgen::closure::Closure<dyn FnMut()>,
            )>,
        );
        Effect::new(move || {
            let Some(element) = list.get() else { return };
            measure();
            let on_resize = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(measure);
            if let Ok(o) = web_sys::ResizeObserver::new(wasm_bindgen::JsCast::unchecked_ref(
                on_resize.as_ref(),
            )) {
                o.observe(&element);
                observer.set_value(Some((o, on_resize)));
            }
        });
        // The chosen tab is bold, so a little wider: measured again once it is drawn.
        Effect::new(move || {
            chosen.track();
            if !short.get_untracked() {
                crate::shell::views::after_render(measure);
            }
        });
        on_cleanup(move || {
            let _ = observer.try_with_value(|o| {
                if let Some((o, _)) = o {
                    o.disconnect();
                }
            });
        });
    }
    let keys: Vec<&'static str> = tabs.iter().map(|(k, ..)| *k).collect();
    let tab_id = {
        let id = id.clone();
        move |key: &str| format!("{id}-tab-{key}")
    };
    let keydown = {
        let (keys, tab_id) = (keys.clone(), tab_id.clone());
        move |ev: leptos::ev::KeyboardEvent| {
            let skip = hidden.get_untracked();
            let keys: Vec<&'static str> =
                keys.iter().copied().filter(|k| !skip.contains(k)).collect();
            let Some(at) = keys.iter().position(|k| *k == chosen.get_untracked()) else {
                return;
            };
            let next = match ev.key().as_str() {
                "ArrowRight" => (at + 1) % keys.len(),
                "ArrowLeft" => (at + keys.len() - 1) % keys.len(),
                "Home" => 0,
                "End" => keys.len() - 1,
                _ => return,
            };
            ev.prevent_default();
            chosen.set(keys[next]);
            focus(&tab_id(keys[next]));
        }
    };
    view! {
        <div node_ref=list role="tablist" class="tabs" class:tabs--file=file class:tabs--short=move || short.get()
            aria-label=label on:keydown=keydown>
            {tabs
                .into_iter()
                .map(|(key, text, short)| {
                    let on = move || chosen.get() == key;
                    // On phones the short label shows instead; the name is what is seen.
                    let label = match short {
                        // In a file the full label stays the tab's name (ADR-0111).
                        Some(short) => view! {
                            <span class="tabs__long">{text}</span>
                            <span class="tabs__short" aria-hidden=file.then_some("true")>{short}</span>
                        }.into_any(),
                        None => text.into_any(),
                    };
                    view! {
                        <button type="button" role="tab" class="tabs__tab" id=tab_id(key)
                            hidden=move || hidden.with(|h| h.contains(&key))
                            aria-selected=move || on().to_string()
                            aria-controls=format!("{id}-panel-{key}")
                            tabindex=move || if on() { "0" } else { "-1" }
                            on:click=move |_| chosen.set(key)>
                            {label}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// One tab of a [`TabList`]: its key, its label, and a shorter label for phones, if the
/// label is long (e.g. "Doku" for "Dokumentation").
pub type Tab = (&'static str, String, Option<String>);

/// Where a part stands when its tabs become columns ([`Parts`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Start,
    End,
    Below,
}

/// How [`Parts`] shows its parts (chapter 8.6.5, *Tabs*): always in tabs (separate tasks),
/// or side by side from a width and in tabs below it (parts used together).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabsMode {
    Always,
    /// Columns from 60rem, else tabs.
    ColumnsFrom60,
    /// Columns from 84rem (a part needs 40rem, e.g. the org chart), else tabs.
    ColumnsFrom84,
    /// From 84rem the parts at the end (a map) beside the chosen part at the start, whose
    /// tabs alone are offered; else tabs (*Lage*, ADR-0099).
    BesideFrom84,
}

/// The width in rem from which [`TabsMode::BesideFrom84`] puts its parts side by side, as
/// the container query in `app.css` does.
const BESIDE_FROM_REM: f64 = 84.0;

/// Whether `element` is at least `rem` wide, in the root's font size.
fn wide_enough(element: &web_sys::Element, rem: f64) -> bool {
    let root = web_sys::window()
        .and_then(|w| {
            let html = w.document()?.document_element()?;
            w.get_computed_style(&html).ok().flatten()
        })
        .and_then(|style| style.get_property_value("font-size").ok())
        .and_then(|size| size.trim_end_matches("px").parse::<f64>().ok())
        .unwrap_or(16.0);
    f64::from(element.client_width()) >= rem * root
}

/// One part of [`Parts`]: its key, label, short label, column and content.
pub struct Part {
    pub key: &'static str,
    pub label: String,
    pub short: Option<String>,
    pub column: Column,
    pub content: AnyView,
}

/// The chosen part of the page's [`Parts`], for its sections: an action that needs
/// another part shows it first (e.g. *Auf der Karte setzen*). A Leptos context.
#[derive(Clone, Copy)]
pub struct PageTabs(pub RwSignal<&'static str>);

impl PageTabs {
    /// Shows the part `key`.
    pub fn show(self, key: &'static str) {
        self.0.set(key);
    }
}

// [impl->dsn~page-tabs~6]
/// A page's parts in tabs, or side by side where `mode` allows and there is room (chapter
/// 8.6.5, *Tabs*). Hidden parts stay in the page, so their input survives; the tab list is
/// [`TabList`] (WAI-ARIA tabs).
#[component]
pub fn Parts(
    #[prop(into)] id: String,
    /// What the tabs are, for screen readers.
    #[prop(into)]
    label: String,
    parts: Vec<Part>,
    chosen: RwSignal<&'static str>,
    mode: TabsMode,
) -> impl IntoView {
    let tabs = parts
        .iter()
        .map(|p| (p.key, p.label.clone(), p.short.clone()))
        .collect();
    let class = match mode {
        TabsMode::Always => "parts parts--always",
        TabsMode::ColumnsFrom60 => "parts parts--columns parts--from-60",
        TabsMode::ColumnsFrom84 => "parts parts--columns parts--from-84",
        TabsMode::BesideFrom84 => "parts parts--beside",
    };
    // [impl->dsn~page-tabs~6]
    // Beside: where the page is wide, the end's parts always show and are no tabs; one of
    // them chosen gives way to the start's part chosen last.
    let node = NodeRef::<leptos::html::Div>::new();
    let wide = RwSignal::new(false);
    let ends: Vec<&'static str> = parts
        .iter()
        .filter(|p| p.column == Column::End)
        .map(|p| p.key)
        .collect();
    let starts: Vec<&'static str> = parts
        .iter()
        .filter(|p| p.column != Column::End)
        .map(|p| p.key)
        .collect();
    let hidden = Signal::derive({
        let ends = ends.clone();
        move || if wide.get() { ends.clone() } else { Vec::new() }
    });
    if mode == TabsMode::BesideFrom84 && !starts.is_empty() {
        let last_start = StoredValue::new(starts[0]);
        Effect::new(move || {
            let key = chosen.get();
            if starts.contains(&key) {
                last_start.set_value(key);
            } else if wide.get() {
                chosen.set(last_start.get_value());
            }
        });
        let observer = StoredValue::new_local(
            None::<(
                web_sys::ResizeObserver,
                wasm_bindgen::closure::Closure<dyn FnMut()>,
            )>,
        );
        Effect::new(move || {
            let Some(element) = node.get() else { return };
            let measured: web_sys::Element = element.clone().into();
            let measure = move || wide.set(wide_enough(&measured, BESIDE_FROM_REM));
            measure();
            let on_resize = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(measure);
            if let Ok(o) = web_sys::ResizeObserver::new(wasm_bindgen::JsCast::unchecked_ref(
                on_resize.as_ref(),
            )) {
                o.observe(&element);
                observer.set_value(Some((o, on_resize)));
            }
        });
        on_cleanup(move || {
            let _ = observer.try_with_value(|o| {
                if let Some((o, _)) = o {
                    o.disconnect();
                }
            });
        });
    }
    let panel = {
        let id = id.clone();
        move |part: Part| {
            let key = part.key;
            view! {
                <div role="tabpanel" id=format!("{id}-panel-{key}") aria-labelledby=format!("{id}-tab-{key}")
                    class="parts__part" class:parts__part--chosen=move || chosen.get() == key>
                    {part.content}
                </div>
            }
        }
    };
    let mut columns: [Vec<AnyView>; 3] = Default::default();
    for part in parts {
        let at = match part.column {
            Column::Start => 0,
            Column::End => 1,
            Column::Below => 2,
        };
        columns[at].push(panel(part).into_any());
    }
    let [start, end, below] = columns;
    view! {
        <div class=class node_ref=node>
            <TabList id=id.clone() label tabs chosen hidden />
            <div class="parts__grid">
                <div class="parts__column">{start}</div>
                <div class="parts__column">{end}</div>
                {below}
            </div>
        </div>
    }
}

/// One part of a page with [`TabList`]: shown while its tab is chosen. Hidden parts stay
/// on the page, so unsaved input survives switching (ADR-0029).
#[component]
pub fn TabPanel(
    #[prop(into)] id: String,
    key: &'static str,
    chosen: RwSignal<&'static str>,
    children: Children,
) -> impl IntoView {
    view! {
        <div role="tabpanel" class="tabs__panel" id=format!("{id}-panel-{key}")
            aria-labelledby=format!("{id}-tab-{key}") hidden=move || chosen.get() != key>
            {children()}
        </div>
    }
}

// [impl->dsn~record-overview~4]
/// How long ago `at` was, e.g. "(vor 59 Min.)", counted on every 30 seconds, so a value's
/// age is seen at a glance. Not announced as it changes.
#[component]
pub fn Ago(at: u64) -> impl IntoView {
    let now = RwSignal::new(crate::core::now_ms());
    if let Ok(tick) = set_interval_with_handle(
        move || now.set(crate::core::now_ms()),
        std::time::Duration::from_secs(30),
    ) {
        on_cleanup(move || tick.clear());
    }
    view! {
        <span class="ago">{move || format!("({})", crate::text::ago(now.get().saturating_sub(at)))}</span>
    }
}

// [impl->dsn~unit-overview~3]
/// A preview card (*Vorschau*) for a link (`children`): shown after a short rest of the
/// pointer on it or while the keyboard is on it, never by touch alone, so a tap still just
/// follows the link. It stays while the pointer moves onto it, and Esc hides it without
/// moving the pointer or the focus (WCAG 1.4.13). Its words are the link's description
/// (`aria-describedby` the `id`), so a screen reader hears them too. The card is a
/// `role="tooltip"`: text only, nothing to operate.
#[component]
pub fn Peek(
    /// The card's ID, for the link's `aria-describedby`.
    id: String,
    /// What the card shows.
    card: ViewFn,
    children: Children,
) -> impl IntoView {
    let hidden = RwSignal::new(false);
    // Where it is: the pointer resting on it, or the focus in it. Esc goes to the focused
    // element, not to the one under the pointer, so it is heard on the window.
    let (pointer, focused) = (RwSignal::new(false), RwSignal::new(false));
    let esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape"
            && (pointer.get_untracked() || focused.get_untracked())
            && !hidden.get_untracked()
        {
            hidden.set(true);
            ev.stop_propagation();
        }
    });
    on_cleanup(move || esc.remove());
    view! {
        <span class="peek" class:peek--hidden=move || hidden.get()
            on:mouseenter=move |_| pointer.set(true)
            on:mouseleave=move |_| {
                pointer.set(false);
                hidden.set(false);
            }
            on:focusin=move |_| focused.set(true)
            on:focusout=move |_| {
                focused.set(false);
                hidden.set(false);
            }>
            {children()}
            <span class="peek__card" role="tooltip" id=id>{card.run()}</span>
        </span>
    }
}

/// One entry of a history: time, what happened, who.
/// One entry of a history: when (ms), what, by whom.
pub type HistoryEntry = (u64, String, String);

/// The history of a record (status changes): collapsed, every entry with time and person,
/// and a day mark where the day changes (ADR-0114).
#[component]
pub fn History(#[prop(into)] entries: Signal<Vec<HistoryEntry>>) -> impl IntoView {
    view! {
        <details class="history-list">
            <summary>{crate::text::transport_history()}</summary>
            <ol>
                {move || {
                    crate::core::with_day_marks(entries.get(), |e| e.0)
                        .into_iter()
                        .map(|(mark, (at, what, by))| view! {
                            {mark.map(|m| view! { <DayMark at=m /> })}
                            <li><Clock at /> " " {what} " · " {by}</li>
                        })
                        .collect_view()
                }}
            </ol>
        </details>
    }
}

// [impl->dsn~moments~2]
/// A day mark in a list in time order (ADR-0114): weekday and date, as an item of its own
/// before the first entry of a day.
#[component]
pub fn DayMark(at: u64) -> impl IntoView {
    view! {
        <li class="day-mark"><time datetime=crate::core::iso_day(at)>{crate::core::day_label(at)}</time></li>
    }
}

/// A time of day in a list with day marks: `HH:MM`, the full date and time as tooltip.
#[component]
pub fn Clock(at: u64) -> impl IntoView {
    view! {
        <time datetime=crate::core::iso_time(at) title=crate::core::date_time(at)>{crate::core::clock(at)}</time>
    }
}

/// A moment that stands on its own, not in a list (ADR-0114): day and time, the full date
/// and time as tooltip.
#[component]
pub fn Moment(at: u64) -> impl IntoView {
    view! {
        <time datetime=crate::core::iso_time(at) title=crate::core::date_time(at)>{crate::core::moment(at)}</time>
    }
}

/// A button that moves something on: its visible text, its accessible name (with what it
/// acts on), whether it is the quiet kind (cancel, withdraw), and what it does.
pub struct Action {
    /// Visible text.
    pub text: &'static str,
    /// Accessible name.
    pub label: String,
    /// Quiet style for actions that end something.
    pub quiet: bool,
    /// What it does.
    pub run: Callback<()>,
}

/// A row of small action buttons.
#[component]
pub fn Actions(actions: Vec<Action>) -> impl IntoView {
    view! {
        <div class="row">
            {actions
                .into_iter()
                .map(|a| {
                    let class = if a.quiet {
                        "button button--small button--quiet"
                    } else {
                        "button button--small"
                    };
                    let run = a.run;
                    view! {
                        <button type="button" class=class aria-label=a.label on:click=move |_| run.run(())>
                            {a.text}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

// [impl->dsn~choice-control~2]
/// *Auswahl*, choosing one of a few (ADR-0112): native radio buttons in a fieldset with its
/// legend (one tab stop, arrow keys, the group's name read out), drawn as chips, or with
/// `segments` as one bar for up to four short options. The chosen one is filled and has a
/// check mark, never colour alone; with `icons`, the mark takes the chosen one's icon
/// place. A chip keeps its size when chosen (see [`ChoiceText`]), so nothing moves. With
/// `short`, each option shows its short form and keeps the full text as its name and
/// tooltip (e.g. "Kontrast" for "Hoher Kontrast").
#[component]
pub fn RadioChips(
    legend: &'static str,
    name: &'static str,
    options: Vec<(String, String)>,
    value: RwSignal<String>,
    /// One bar of segments instead of chips that wrap.
    #[prop(optional)]
    segments: bool,
    #[prop(optional)] short: Option<fn(&str) -> String>,
    /// An icon per option (by ID), shown before or, in segments, above the text.
    #[prop(optional)]
    icons: Option<fn(&str) -> &'static str>,
    /// Called with the chosen option, e.g. to apply a theme at once.
    #[prop(optional)]
    on_change: Option<Callback<String>>,
    /// The fieldset's ID.
    #[prop(optional)]
    id: Option<&'static str>,
) -> impl IntoView {
    let items = options
        .into_iter()
        .map(|(option, text)| {
            let shown = short.map(|f| f(&option)).filter(|s| *s != text);
            let icon = icons.map(|f| f(&option));
            let checked = {
                let option = option.clone();
                move || value.get() == option
            };
            let label = match shown {
                Some(s) => view! {
                    <ChoiceText text=s title=text.clone() />
                    <span class="visually-hidden">{text}</span>
                }
                .into_any(),
                None => view! { <ChoiceText text /> }.into_any(),
            };
            view! {
                <label class="choice chip">
                    <input type="radio" name=name prop:checked=checked
                        on:change=move |_| {
                            value.set(option.clone());
                            if let Some(f) = on_change {
                                f.run(option.clone());
                            }
                        } />
                    {icon.map(|name| view! { <Icon name /> })}
                    {label}
                </label>
            }
        })
        .collect_view();
    view! {
        <fieldset class="choices" class:choices--segments=segments id=id>
            <legend>{legend}</legend>
            {if segments {
                view! {
                    <div class="segments-box">
                        <div class="segments" class:segments--icons=icons.is_some()>{items}</div>
                    </div>
                }
                .into_any()
            } else {
                items.into_any()
            }}
        </fieldset>
    }
}

/// A chip's visible text. A radio chip keeps the check mark's room beside it in every
/// state, so choosing one neither widens it nor moves its neighbours (ADR-0112). With
/// `title`, the text is a short form and the title the full one, for the tooltip.
#[component]
pub fn ChoiceText(
    #[prop(into)] text: String,
    #[prop(optional)] title: Option<String>,
) -> impl IntoView {
    match title {
        Some(title) => view! {
            <span class="choice__text"><abbr title=title aria-hidden="true">{text}</abbr></span>
        }
        .into_any(),
        None => view! { <span class="choice__text">{text}</span> }.into_any(),
    }
}

/// Choices as chips: any number of them (checkboxes) in a fieldset with a legend. With
/// `short`, each chip shows the short form (by ID) and keeps the full text for screen
/// readers and as its tooltip, so many fit on a line (the icon rules).
#[component]
pub fn CheckChips(
    legend: &'static str,
    options: Vec<(String, String)>,
    value: RwSignal<BTreeSet<String>>,
    #[prop(optional)] short: Option<fn(&str) -> String>,
    /// Choices that cannot be taken now (shown, but not to be ticked).
    #[prop(optional)]
    disabled: Option<Signal<BTreeSet<String>>>,
    /// The fieldset's ID, e.g. to move the focus to it.
    #[prop(optional)]
    id: Option<&'static str>,
) -> impl IntoView {
    view! {
        <fieldset class="choices" id=id>
            <legend>{legend}</legend>
            {options
                .into_iter()
                .map(|(id, text)| {
                    let shown = short.map(|f| f(&id));
                    let checked = {
                        let id = id.clone();
                        move || value.with(|s| s.contains(&id))
                    };
                    let off = {
                        let id = id.clone();
                        move || disabled.is_some_and(|d| d.with(|d| d.contains(&id)))
                    };
                    view! {
                        <label class="choice chip">
                            <input type="checkbox" prop:checked=checked prop:disabled=off
                                on:change=move |ev| {
                                    let on = event_target_checked(&ev);
                                    value.update(|s| {
                                        if on {
                                            s.insert(id.clone());
                                        } else {
                                            s.remove(&id);
                                        }
                                    });
                                } />
                            {match shown.filter(|s| *s != text) {
                                Some(s) => view! {
                                    <ChoiceText text=s title=text.clone() />
                                    <span class="visually-hidden">{text.clone()}</span>
                                }.into_any(),
                                None => view! { <ChoiceText text=text.clone() /> }.into_any(),
                            }}
                        </label>
                    }
                })
                .collect_view()}
        </fieldset>
    }
}

// [impl->dsn~person-suggestions~1]
/// Suggestions for a text input (native `datalist`, id `{id}`): people, call signs; the
/// input names it with `list`, and anything else can still be typed.
#[component]
pub fn Suggestions(
    #[prop(into)] id: String,
    #[prop(into)] values: Signal<Vec<String>>,
    /// For people: each option shows the person's display name, its value stays the user
    /// ID (ORG-7).
    #[prop(optional)]
    core: Option<crate::core::Handle>,
) -> impl IntoView {
    view! {
        <datalist id=id>
            {move || {
                let values = values.get();
                if let Some(core) = core {
                    let users: Vec<ordo_core::UserId> =
                        values.iter().filter_map(|v| v.parse().ok()).collect();
                    crate::core::request_avatars(core, &users);
                }
                values
                    .into_iter()
                    .map(|p| {
                        let label = core.map(|c| crate::shell::profile::display_text(c, &p)).filter(|l| *l != p);
                        view! { <option value=p.clone()>{label}</option> }
                    })
                    .collect_view()
            }}
        </datalist>
    }
}

/// The people of the incident, for person fields of forms (provided by the patient view).
#[derive(Clone, Copy)]
pub struct IncidentPeople(pub Signal<Vec<String>>, pub crate::core::Handle);

// [impl->dsn~list-keys~1]
/// Moves the focus to the next or previous item of a list marked `data-keys="list"`, with
/// `j`/Arrow Down or `k`/Arrow Up, when the focus is on a link, button or summary inside
/// one of its items and no modifier is held (ADR-0051). At either end the focus stays.
/// Returns whether it handled the key.
pub fn move_in_list(ev: &web_sys::KeyboardEvent) -> bool {
    use wasm_bindgen::JsCast;
    let modified = ev.ctrl_key() || ev.meta_key() || ev.alt_key() || ev.shift_key();
    let Some(forward) = list_direction(&ev.key(), modified) else {
        return false;
    };
    let Some(active) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.active_element())
    else {
        return false;
    };
    if !matches!(active.tag_name().as_str(), "A" | "BUTTON" | "SUMMARY") {
        return false;
    }
    let Ok(Some(item)) = active.closest("[data-keys=list] > li") else {
        return false;
    };
    let mut next = if forward {
        item.next_element_sibling()
    } else {
        item.previous_element_sibling()
    };
    // Skip items without anything to focus.
    while let Some(candidate) = next {
        if let Ok(Some(target)) = candidate.query_selector(FOCUSABLE)
            && let Ok(target) = target.dyn_into::<web_sys::HtmlElement>()
        {
            ev.prevent_default();
            let _ = target.focus();
            return true;
        }
        next = if forward {
            candidate.next_element_sibling()
        } else {
            candidate.previous_element_sibling()
        };
    }
    // At the end: the key is used up, the focus stays.
    ev.prevent_default();
    true
}

// [impl->dsn~list-keys~1]
/// The direction a key moves in a list: `Some(true)` down, `Some(false)` up, `None` for
/// any other key or with a modifier held.
fn list_direction(key: &str, modified: bool) -> Option<bool> {
    match (key, modified) {
        ("j" | "ArrowDown", false) => Some(true),
        ("k" | "ArrowUp", false) => Some(false),
        _ => None,
    }
}

/// What the list keys move the focus to within an item.
const FOCUSABLE: &str = "a[href], button:not([hidden]):not([disabled]), summary";

#[cfg(test)]
mod tests {
    use super::list_direction;

    // [utest->dsn~list-keys~1]
    #[test]
    fn j_and_k_move_like_the_arrows_and_never_with_a_modifier() {
        assert_eq!(list_direction("j", false), Some(true));
        assert_eq!(list_direction("ArrowDown", false), Some(true));
        assert_eq!(list_direction("k", false), Some(false));
        assert_eq!(list_direction("ArrowUp", false), Some(false));
        assert_eq!(list_direction("j", true), None, "Ctrl+J is the palette's");
        assert_eq!(list_direction("J", false), None);
        assert_eq!(list_direction("x", false), None);
    }
}

// [impl->dsn~building-blocks~1]
/// The tone of a status (ADR-0102): always shown with an icon or shape and a word, never by
/// colour alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Attention,
    Urgent,
    Neutral,
}

impl Tone {
    fn key(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Attention => "attention",
            Self::Urgent => "urgent",
            Self::Neutral => "neutral",
        }
    }
}

// [impl->dsn~building-blocks~1]
/// A state in a word, its tone as colour and its icon (if any) as shape.
#[component]
pub fn StatusTag(
    tone: Tone,
    #[prop(optional)] icon: Option<&'static str>,
    #[prop(into)] text: String,
) -> impl IntoView {
    view! {
        <span class=format!("status-tag status-tag--{}", tone.key())>
            {icon.map(|name| view! { <Icon name /> })}
            <span>{text}</span>
        </span>
    }
}

// [impl->dsn~building-blocks~1]
/// The head of a section: icon, title, number and one action at the right. It belongs to
/// the rows below it and stands apart from the section above (ADR-0102).
#[component]
pub fn SectionHead(
    /// ID of the title, for the section's `aria-labelledby`.
    #[prop(into)]
    id: String,
    #[prop(optional)] icon: Option<&'static str>,
    #[prop(into)] title: String,
    #[prop(optional, into)] count: Option<Signal<usize>>,
    /// The one action at the right, e.g. "+ Neu".
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView {
    view! {
        <div class="section-head">
            {icon.map(|name| view! { <span class="section-head__icon"><Icon name /></span> })}
            <h3 id=id class="section-head__title">
                {title}
                {count.map(|n| view! { " " <span class="section-head__count">{move || n.get()}</span> })}
            </h3>
            {children.map(|c| view! { <div class="section-head__action">{c()}</div> })}
        </div>
    }
}

// [impl->dsn~building-blocks~1]
/// One item of a list: time and text at the left, the text taking the free width; the
/// status tag and the icon actions at the right, in columns that line up (ADR-0102).
#[component]
pub fn ItemRow(
    #[prop(optional, into)] time: Option<String>,
    #[prop(optional)] status: Option<AnyView>,
    #[prop(optional)] actions: Option<AnyView>,
    /// More classes, e.g. what the item is.
    #[prop(optional, into)]
    class: String,
    children: Children,
) -> impl IntoView {
    view! {
        <li class=format!("item-row {class}")>
            <span class="item-row__time">{time}</span>
            <span class="item-row__text">{children()}</span>
            <span class="item-row__status">{status}</span>
            <span class="item-row__actions">{actions}</span>
        </li>
    }
}

// [impl->dsn~building-blocks~1]
/// Read values in a grid, several per line: label above value, small.
#[component]
pub fn KeyValues(items: Vec<(String, String)>) -> impl IntoView {
    view! {
        <dl class="key-values">
            {items.into_iter().map(|(key, value)| view! {
                <div><dt>{key}</dt><dd>{value}</dd></div>
            }).collect_view()}
        </dl>
    }
}

// [impl->dsn~building-blocks~1]
/// Nothing here yet: an icon, one sentence, and the way on (`children`, e.g. a link).
#[component]
pub fn EmptyState(
    icon: &'static str,
    #[prop(into)] text: String,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <p class="empty-state">
            <Icon name=icon />
            <span>{text}</span>
            {children.map(|c| view! { " " {c()} })}
        </p>
    }
}

// [impl->dsn~building-blocks~1]
/// The dialog of a [`CreateButton`]: a form inside closes it once it saved (a context).
#[derive(Clone, Copy)]
pub struct CreateOpen(pub RwSignal<bool>);

impl CreateOpen {
    /// Closes the dialog after a successful save, where there is one.
    pub fn done(this: Option<Self>) {
        if let Some(Self(open)) = this {
            open.set(false);
        }
    }
}

// [impl->dsn~building-blocks~1]
/// "+ Neu" at a list's head: its form opens in the edit dialog, nothing to create stands
/// open on the page (ADR-0102). The form calls [`CreateOpen::done`] when it saved.
#[component]
pub fn CreateButton(
    /// The dialog's ID; the button's is `{id}-open`.
    #[prop(into)]
    id: String,
    /// The button's word, e.g. "Einsatzmittel".
    #[prop(into)]
    word: String,
    /// The dialog's heading, e.g. "Einsatzmittel hinzufügen", and the button's name.
    #[prop(into)]
    title: String,
    /// Whether the dialog is open, where something else opens it too (e.g. a unit's
    /// "Auftrag geben").
    #[prop(optional)]
    open: Option<RwSignal<bool>>,
    children: ChildrenFn,
) -> impl IntoView {
    let open = open.unwrap_or_else(|| RwSignal::new(false));
    let back = format!("{id}-open");
    view! {
        <button id=back.clone() type="button" class="button button--small" aria-label=title.clone()
            on:click=move |_| open.set(true)>
            <Icon name="plus" />{word}
        </button>
        <EditDialog id=id open=Signal::derive(move || open.get()) on_close=Callback::new(move |()| open.set(false))
            title=Signal::derive(move || title.clone()) back=Signal::derive(move || back.clone())>
            <leptos::context::Provider value=CreateOpen(open)>{children()}</leptos::context::Provider>
        </EditDialog>
    }
}

// [impl->dsn~building-blocks~1]
// [impl->dsn~auftrag-card~1]
/// One action at hand, the rest behind "⋯" (ADR-0102, ADR-0104): the first action shows as a
/// button; the others open in a menu over the page from the menu button, named for its item
/// (`label`, e.g. "Weitere Schritte: RTW für UHS Eingang"). The menu is a popover: it never
/// pushes the card, no card clips it, a click outside or Escape closes it, and choosing an
/// item closes it. Actions that end something (`quiet`) come last, set apart. On phones it
/// opens as a sheet at the bottom.
#[component]
pub fn MoreActions(
    /// Unique on the page; the menu's ID is `{id}-menu`.
    #[prop(into)]
    id: String,
    #[prop(into)] label: String,
    actions: Vec<Action>,
    /// Every action in the menu, none at hand (e.g. a position of the command structure).
    #[prop(optional)]
    menu_only: bool,
) -> impl IntoView {
    use wasm_bindgen::JsCast;
    let mut actions = actions.into_iter();
    let first: Vec<Action> = actions.by_ref().take(usize::from(!menu_only)).collect();
    let (ending, rest): (Vec<Action>, Vec<Action>) = actions.partition(|a| a.quiet);
    let menu_id = format!("{id}-menu");
    let button = NodeRef::<leptos::html::Button>::new();
    // Where the menu stands on wide screens: under its button, its right edge at the
    // button's, or above it where there is no room below.
    let (top, right) = (RwSignal::new(None::<f64>), RwSignal::new(None::<f64>));
    let place = move |ev: leptos::ev::Event| {
        let Some(menu) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            return;
        };
        let (Some(b), Some(w)) = (button.get_untracked(), web_sys::window()) else {
            return;
        };
        let width = w.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
        let height = w
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        if !menu.matches(":popover-open").unwrap_or(false) || width <= 640.0 {
            top.set(None);
            right.set(None);
            return;
        }
        let r = b.get_bounding_client_rect();
        let own = f64::from(menu.offset_height());
        let below = r.bottom() + 4.0;
        top.set(Some(if below + own > height && r.top() - 4.0 - own > 0.0 {
            r.top() - 4.0 - own
        } else {
            below
        }));
        right.set(Some((width - r.right()).max(0.0)));
    };
    let item = move |a: Action, end: bool, menu: String| {
        let run = a.run;
        view! {
            <li>
                <button type="button" class="more-actions__item" class:more-actions__item--end=end
                    aria-label=a.label popovertarget=menu popovertargetaction="hide"
                    on:click=move |_| run.run(())>
                    {a.text}
                </button>
            </li>
        }
    };
    let has_menu = !rest.is_empty() || !ending.is_empty();
    view! {
        <div class="more-actions">
            <Actions actions=first />
            {has_menu.then(|| {
                let (m1, m2, m3) = (menu_id.clone(), menu_id.clone(), menu_id.clone());
                view! {
                    <button type="button" node_ref=button id=format!("{id}-button") class="button button--small icon-button"
                        popovertarget=m1 aria-label=label.clone() data-tip=label>
                        <Icon name="ellipsis" />
                    </button>
                    <div id=menu_id.clone() popover="auto" class="more-actions__panel" on:toggle=place
                        style:top=move || top.get().map(|t| format!("{t}px"))
                        style:right=move || right.get().map(|r| format!("{r}px"))>
                        <ul class="more-actions__list">
                            {rest.into_iter().map(|a| item(a, false, m2.clone())).collect_view()}
                            {ending.into_iter().map(|a| item(a, true, m3.clone())).collect_view()}
                        </ul>
                    </div>
                }
            })}
        </div>
    }
}

// [impl->dsn~auftrag-card~1]
/// One object of an item as a chip (ADR-0104): its icon and value, e.g. 📍 "Bühne Nord";
/// a tap opens its dialog. With nothing set, it is dashed and says what to set ("Ort
/// setzen"). `label` names the action with its item; the chip's name adds its value.
#[component]
pub fn ObjectChip(
    icon: &'static str,
    #[prop(into)] value: String,
    #[prop(into)] label: String,
    #[prop(optional)] empty: bool,
    #[prop(optional, into)] id: Option<String>,
    on_click: Callback<()>,
) -> impl IntoView {
    // The name holds what the chip shows (WCAG 2.5.3): "Pin: Patient: Bühne Nord – Auf der Karte".
    let name = format!("{label} – {value}");
    view! {
        <button type="button" id=id class="object-chip" class:object-chip--empty=empty
            aria-haspopup="dialog" aria-label=name on:click=move |_| on_click.run(())>
            <Icon name=icon /><span class="object-chip__value">{value}</span>
            {(!empty).then(|| view! { <Icon name="chevron-right" /> })}
        </button>
    }
}
