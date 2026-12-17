//! Device state, connection and local storage of the web app.
//!
//! The replica works without a connection; the WebSocket connects, reconnects after a
//! loss, and exchanges messages. Everything is saved to browser storage after each
//! change, so a reload or a closed tab loses nothing (UX-5).
//!
//! Pairing data (with the device's private key) and the replica (with compartment data
//! keys) are stored encrypted (ADR-0041, see `vault`); older plain-text items are encrypted
//! on first load.

use leptos::prelude::*;
use ordo_contracts::TriageCategory;
use ordo_core::{DeviceId, IncidentId, KeyId, ServerName, Ulid, UserId};
use ordo_crypto::EventSigner;
use ordo_crypto::ed25519_dalek::SigningKey;
use ordo_med_patients::{
    self as patients, AidStationCreated, AidStationKind, Registered, Retriaged, hospitals, orders,
    record, transport,
};
use ordo_sync::incidents::{self, IncidentState, Planned, Registry, RoleChange, StateChanged};
use ordo_sync::message::{
    self, ClientMessage, DeviceInfo, IncidentSummary, Rejection, ServerMessage,
};
use ordo_sync::{AppliedEvent, EventKind, Replica, ReplicaState};
use ordo_units::{self as units, StatusChanged, UnitAdded, UnitRegister};
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{BinaryType, CloseEvent, MessageEvent, WebSocket};

use crate::{text, vault};

const PAIRING_KEY: &str = "ordo.pairing";
const REPLICA_KEY: &str = "ordo.replica";
const RECONNECT_MS: i32 = 3_000;
/// Silence after which the app asks the server whether the line is alive (`ping`).
const PING_AFTER_MS: u64 = 10_000;
/// Silence after which the app gives an open connection up.
const DEAD_AFTER_MS: u64 = 25_000;
/// How long a connection attempt may hang before the app gives it up and tries anew: one
/// begun while the network was gone must not hold back the next once it is back.
const ATTEMPT_DEAD_AFTER_MS: u64 = 10_000;
/// How often the app checks the line.
const WATCH_EVERY_MS: i32 = 5_000;

/// What a device needs to know about itself (prototype pairing).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pairing {
    /// User ID, e.g. `anna@ordo.example.org`.
    pub user: String,
    /// Device ID (ULID).
    pub device: String,
    /// Ed25519 private key, 64 hex characters.
    pub private_key: String,
    /// The incident to work on; empty until one is chosen (ADR-0046).
    pub incident: String,
    /// Name of an incident this device is planning: recorded once the server lets the
    /// device write to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
}

/// State of the connection to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    /// No connection; retrying.
    Offline,
    /// Connecting.
    Connecting,
    /// Connected.
    Online,
}

/// Everything the app works with.
pub struct Core {
    /// The incident, once one is chosen.
    pub incident: Option<IncidentId>,
    /// The incidents the user may open, as last listed by the server.
    pub incidents: Option<Vec<IncidentSummary>>,
    /// The people the server knows, as last listed (for granting roles).
    pub people: Vec<UserId>,
    /// The incident's map region, as last reported (MAP-8).
    pub map_region: Option<ordo_sync::message::MapRegion>,
    /// The ticket to read the incident's map region, asked on every connection (ADR-0062).
    pub map_ticket: Option<String>,
    /// The last guest code made on this device (ADR-0077), to show as QR code.
    pub guest_pass: Option<ordo_sync::message::GuestPass>,
    /// The last answer to an address search (ADR-0066).
    pub geocoded: Option<ordo_sync::message::Geocoded>,
    /// The organisation roles, as last reported (ORG-9; administrators only).
    pub organisation_roles: Option<Vec<ordo_sync::message::OrganisationRole>>,
    /// The local login accounts, as last reported (ORG-10; administrators only).
    pub accounts: Option<ordo_sync::message::Accounts>,
    /// Answers about accounts so far (to tell a new answer from the last one).
    pub account_answers: u64,
    /// The upstream login providers, as last reported (ORG-11; administrators only).
    pub login_providers: Option<ordo_sync::message::LoginProviders>,
    /// Answers about login providers so far.
    pub provider_answers: u64,
    /// An incident being planned on this device (name), see [`Pairing::plan`].
    plan: Option<String>,
    /// Counts the server's welcomes: views that ask the server for lists ask again after
    /// every new connection.
    pub welcomes: u64,
    /// Reconnect at once after the connection closes (roles changed), not after a pause.
    reconnect_now: bool,
    /// Profile pictures as `data:` URLs (`None`: the person has none), while the app runs.
    pub avatars: std::collections::HashMap<UserId, Option<String>>,
    /// Display names as the server sent them with the pictures (ORG-7).
    pub names: std::collections::HashMap<UserId, Option<String>>,
    /// Pictures asked for and not answered yet.
    avatars_asked: std::collections::HashSet<UserId>,
    /// The device's local copy.
    pub replica: Replica,
    /// Connection state.
    pub connection: Connection,
    /// Last text for the screen-reader announcement region.
    pub announcement: String,
    /// Last error, if any.
    pub error: Option<String>,
    /// The device storage refused the last save (full or blocked): input is only kept
    /// in memory until it is sent.
    pub storage_failed: bool,
    /// The server refused the device because its login expired or was ended (ADR-0040).
    pub login_expired: bool,
    /// The device was revoked: its data is deleted, it does not connect again (SEC-4).
    pub revoked: bool,
    /// The devices the user may see, as last listed by the server.
    pub devices: Option<Vec<DeviceInfo>>,
    /// The devices used in an incident, as last listed by the server (ORG-12).
    pub incident_devices: Option<ordo_sync::message::IncidentDevices>,
    /// A revocation sent, announced once the server's new list no longer has the device.
    revoking: Option<DeviceId>,
    /// The view was closed: do not reconnect.
    stopped: bool,
    socket: Option<WebSocket>,
    /// Counts connection attempts: events of an abandoned connection are ignored.
    generation: u64,
    /// When the server was last heard from, or the current attempt started (ms).
    heard_ms: u64,
    /// Whether the server welcomed this connection: it then answers `ping`, map region
    /// and profile requests.
    pub welcomed: bool,
    /// Whether the line is watched (one timer for the app's lifetime).
    watching: bool,
}

/// Handle to the app state, shared by all views.
pub type Handle = StoredValue<Core, LocalStorage>;

impl Core {
    /// Builds the state from pairing data and, if present, the saved replica.
    pub fn new(pairing: &Pairing) -> Result<Self, String> {
        let user: UserId = pairing.user.trim().parse().map_err(|e| format!("{e}"))?;
        let server: ServerName = user.server().parse().map_err(|e| format!("{e}"))?;
        let device = DeviceId(
            pairing
                .device
                .trim()
                .parse::<Ulid>()
                .map_err(|e| crate::text::device_id_invalid(e.to_string()))?,
        );
        let key: [u8; 32] =
            from_hex(pairing.private_key.trim()).ok_or(crate::text::private_key_format())?;
        let incident: Option<IncidentId> = match pairing.incident.trim() {
            "" => None,
            id => Some(id.parse().map_err(|e| format!("{e}"))?),
        };
        let signer = || {
            EventSigner::new(
                SigningKey::from_bytes(&key),
                KeyId::new(&format!("device-{}", device.ulid()), &server).expect("valid key name"),
            )
        };
        // Stored data that cannot be used stops here, before anything is saved: the
        // device never starts empty over it.
        let saved = load_replica().map_err(|e| text::stored_state_unusable(e.to_string()))?;
        let mut replica = match saved {
            Some(state) => Replica::restore(user.clone(), device, signer(), entropy, state)
                .map_err(|e| text::stored_state_unusable(e.to_string()))?,
            None => Replica::new(user, device, signer(), entropy),
        };
        if let Some(incident) = &incident {
            replica.subscribe(incident, "incident");
            replica.subscribe(incident, patients::COMPARTMENT);
            // Only the incident command is granted it (ADR-0071).
            replica.subscribe(incident, ordo_helpers::COMPARTMENT);
        }
        Ok(Self {
            incident,
            incidents: None,
            people: Vec::new(),
            map_region: None,
            map_ticket: None,
            geocoded: None,
            guest_pass: None,
            organisation_roles: None,
            accounts: None,
            account_answers: 0,
            login_providers: None,
            provider_answers: 0,
            plan: pairing.plan.clone(),
            welcomes: 0,
            reconnect_now: false,
            avatars: std::collections::HashMap::new(),
            names: std::collections::HashMap::new(),
            avatars_asked: std::collections::HashSet::new(),
            replica,
            connection: Connection::Offline,
            announcement: String::new(),
            error: None,
            storage_failed: false,
            login_expired: false,
            revoked: false,
            devices: None,
            incident_devices: None,
            revoking: None,
            stopped: false,
            socket: None,
            generation: 0,
            heard_ms: 0,
            welcomed: false,
            watching: false,
        })
    }

    /// The events of `compartment` in the chosen incident (none without one).
    // [impl->dsn~decoded-events~1]
    /// Whether the person's roles give `permission` in the chosen incident (decided by the
    /// server's policies; see [`permission`]).
    pub fn may(&self, permission: &str) -> bool {
        self.incident
            .as_ref()
            .is_some_and(|i| self.replica.may(i, permission))
    }

    /// The chosen incident's events of `compartment`, decoded once and shared (no copy).
    pub fn events(&self, compartment: &str) -> std::sync::Arc<[AppliedEvent]> {
        self.incident
            .as_ref()
            .and_then(|i| self.replica.events_shared(i, compartment).ok())
            .unwrap_or_else(|| std::sync::Arc::from(Vec::new()))
    }

    /// The chosen incident's name, state and roster, from its events.
    pub fn incident_info(&self) -> Option<incidents::Incident> {
        let incident = self.incident.as_ref()?;
        Registry::from_events(&self.events(incidents::COMPARTMENT))
            .get(incident)
            .cloned()
    }

    // [impl->dsn~package-registry~1]
    /// Records an event of `kind` in the chosen incident, with the schema version its module
    /// declares for it.
    fn record_event(&mut self, kind: EventKind, payload: &[u8]) -> Result<(), String> {
        let incident = self
            .incident
            .clone()
            .ok_or(crate::text::no_incident_chosen())?;
        self.replica
            .record(
                &incident,
                kind.compartment,
                kind.module,
                kind.event_type,
                kind.schema,
                payload,
                now_ms(),
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    // [impl->dsn~incident-roles~1]
    /// Records a planned incident once the server lets this device write to it: its name,
    /// and the planner as its commander.
    fn finish_plan(&mut self) {
        let (Some(name), Some(incident)) = (self.plan.clone(), self.incident.clone()) else {
            return;
        };
        if !self.replica.is_granted(&incident, incidents::COMPARTMENT) {
            return;
        }
        let planned = Planned { name }.encode();
        let commander = RoleChange {
            user: self.replica.user().clone(),
            role: COMMANDER.to_owned(),
        }
        .encode();
        if let (Ok(planned), Ok(commander)) = (planned, commander) {
            let ok = self
                .record_event(incidents::kinds::PLANNED, &planned)
                .and_then(|()| self.record_event(incidents::kinds::ROLE_GRANTED, &commander));
            if ok.is_ok() {
                self.plan = None;
                if let Some(mut pairing) = load_pairing() {
                    pairing.plan = None;
                    save_pairing(&pairing);
                }
            }
        }
    }

    // [impl->dsn~ui-texts~3]
    /// Follows the person's profile from the server: tells a language chosen here without
    /// a connection, keeps the server's on the device; true when the page must show another
    /// language (not when entries could not be stored: then it applies at the next start).
    fn follow_profile(&mut self, profile: &ordo_sync::message::Profile) -> bool {
        let kept = preference(crate::i18n::PREFERENCE).filter(|l| !l.is_empty());
        let unsent = preference(crate::i18n::UNSENT).is_some();
        let follow = crate::i18n::follow(
            profile.language.as_deref(),
            kept.as_deref(),
            unsent,
            crate::i18n::language(),
            &browser_languages(),
        );
        // Unsent until the server's answer confirms it.
        if let Some(language) = follow.tell {
            set_preference(crate::i18n::UNSENT, Some("1"));
            self.send(&ClientMessage::SetLanguage(language));
        }
        if follow.confirmed {
            set_preference(crate::i18n::UNSENT, None);
        }
        if let Some(language) = follow.keep {
            set_preference(crate::i18n::PREFERENCE, language.as_deref());
        }
        follow.reload && !self.storage_failed
    }

    /// Whether a message sent now reaches the server.
    pub(crate) fn online(&self) -> bool {
        self.socket
            .as_ref()
            .is_some_and(|s| s.ready_state() == WebSocket::OPEN)
    }

    pub(crate) fn send(&self, message: &ClientMessage) {
        if let (Some(socket), Ok(bytes)) = (&self.socket, message::encode(message))
            && socket.ready_state() == WebSocket::OPEN
        {
            let _ = socket.send_with_u8_array(&bytes);
        }
    }

    fn push(&mut self) {
        if let Some(push) = self.replica.push() {
            self.send(&push);
        }
    }
}

/// Opens the connection and keeps it open: reconnects after a loss, until the device view
/// is closed or the device was revoked.
pub fn connect(core: Handle, revision: RwSignal<u64>) {
    if core
        .try_with_value(|c| c.stopped || c.revoked)
        .unwrap_or(true)
    {
        return;
    }
    let Some(url) = sync_url() else { return };
    watch_line(core, revision);
    let Ok(socket) = WebSocket::new(&url) else {
        schedule_reconnect(core, revision);
        return;
    };
    let generation = core
        .try_update_value(|c| {
            c.generation += 1;
            c.heard_ms = now_ms();
            c.welcomed = false;
            c.generation
        })
        .unwrap_or(0);
    // Events of a connection given up (see `watch_line`) change nothing.
    let current = move || {
        core.try_with_value(|c| c.generation == generation)
            .unwrap_or(false)
    };
    socket.set_binary_type(BinaryType::Arraybuffer);

    // The server opens with a challenge; the hello answering it proves the device key
    // (ADR-0038), see `on_message`.
    let on_open = Closure::<dyn FnMut()>::new(move || {
        if !current() {
            return;
        }
        core.update_value(|c| c.connection = Connection::Online);
        revision.update(|r| *r += 1);
    });
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        if !current() {
            return;
        }
        core.update_value(|c| c.heard_ms = now_ms());
        let Ok(buffer) = event.data().dyn_into::<js_sys::ArrayBuffer>() else {
            return;
        };
        let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
        let Ok(message) = message::decode::<ServerMessage>(&bytes) else {
            return;
        };
        let welcome = matches!(message, ServerMessage::Welcome(_));
        let ticket = match &message {
            ServerMessage::BlobTicket(ticket) => Some(ticket.clone()),
            _ => None,
        };
        if let ServerMessage::DocumentTicket(answer) = &message {
            crate::med::document::on_ticket(answer.clone());
        }
        // [impl->dsn~ui-texts~3]
        // The person's language (ADR-0100): told, kept, or shown after a reload.
        let mut reload = false;
        core.update_value(|c| {
            if let ServerMessage::Profile(profile) = &message {
                reload = c.follow_profile(profile);
            }
            if let ServerMessage::Avatars(list) = &message {
                for a in list {
                    c.avatars_asked.remove(&a.user);
                    c.names.insert(a.user.clone(), a.name.clone());
                    c.avatars.insert(
                        a.user.clone(),
                        a.image.as_deref().map(crate::shell::images::data_url),
                    );
                }
            }
            if let ServerMessage::Incidents(list) = &message {
                c.incidents = Some(list.clone());
            }
            if let ServerMessage::People(list) = &message {
                c.people = list.clone();
            }
            if let ServerMessage::MapRegion(region) = &message
                && region.incident == c.incident
            {
                c.map_region = Some(region.clone());
            }
            if let ServerMessage::MapTicket(t) = &message
                && c.incident.as_ref() == Some(&t.incident)
            {
                c.map_ticket.clone_from(&t.ticket);
            }
            if let ServerMessage::Geocoded(answer) = &message {
                c.geocoded = Some(answer.clone());
            }
            if let ServerMessage::Guest(pass) = &message {
                c.guest_pass = Some(pass.clone());
            }
            if let ServerMessage::OrganisationRoles(list) = &message {
                c.organisation_roles = Some(list.clone());
            }
            if let ServerMessage::LoginProviders(providers) = &message {
                c.login_providers = Some(providers.clone());
                c.provider_answers += 1;
            }
            if let ServerMessage::Accounts(accounts) = &message {
                c.accounts = Some(accounts.clone());
                c.account_answers += 1;
            }
            if let ServerMessage::Devices(list) = &message {
                if let Some(device) = c.revoking
                    && list.iter().all(|d| d.device != device)
                {
                    c.revoking = None;
                    c.announcement = text::device_revoked(short_device(&device));
                }
                c.devices = Some(list.clone());
            }
            if let ServerMessage::IncidentDevices(list) = &message {
                if let Some(device) = c.revoking
                    && list.devices.iter().all(|d| d.device != device)
                {
                    c.revoking = None;
                    c.announcement = text::device_revoked(short_device(&device));
                }
                c.incident_devices = Some(list.clone());
            }
            // Welcomed: the line can be watched.
            if matches!(message, ServerMessage::Welcome(_)) {
                c.welcomed = true;
            }
            // Deliveries confirm sent events: the next batch of the outbox may follow.
            let delivery = matches!(message, ServerMessage::Deliver(_));
            match c.replica.receive(message, now_ms()) {
                Ok(()) => {
                    c.error = None;
                    // Only a welcome proves that the login is valid again.
                    if welcome {
                        c.login_expired = false;
                        c.welcomes += 1;
                        // Questions of a lost connection are asked again.
                        c.avatars_asked.clear();
                        // So are the people already shown: the new connection then
                        // hears when their name or picture changes (ORG-7).
                        let known: Vec<UserId> = c.avatars.keys().cloned().collect();
                        for chunk in known.chunks(200) {
                            c.send(&ClientMessage::GetAvatars(chunk.to_vec()));
                        }
                        c.avatars_asked.extend(known);
                        // [impl->dsn~map-region~3]
                        // A ticket for the incident's map region, valid for this connection's
                        // day (ADR-0062).
                        if let Some(incident) = c.incident.clone() {
                            c.send(&ClientMessage::MapTicket(incident));
                        }
                        // [impl->dsn~ui-texts~3]
                        c.send(&ClientMessage::GetProfile);
                        c.finish_plan();
                    }
                }
                // Roles changed (ADR-0046): the server closes the connection and the
                // device reconnects to receive what it may read now.
                Err(ordo_sync::SyncError::Refused(Rejection::RolesChanged)) => {
                    c.incidents = None;
                    c.reconnect_now = true;
                }
                // An unknown device logs in again, which pairs it anew.
                Err(ordo_sync::SyncError::Refused(
                    Rejection::LoginExpired | Rejection::UnknownDevice,
                )) => {
                    c.login_expired = true;
                }
                // [impl->dsn~device-revocation~1]
                // Revoked: delete the key and all data on this device (remote wipe).
                Err(ordo_sync::SyncError::Refused(Rejection::Revoked)) => {
                    forget_device();
                    c.revoked = true;
                    c.devices = None;
                    c.incident_devices = None;
                    return;
                }
                // [impl->dsn~protocol-versions~2]
                Err(ordo_sync::SyncError::Refused(Rejection::UnsupportedVersion)) => {
                    c.error = Some(text::version_unsupported().to_owned());
                }
                Err(error) => c.error = Some(error.to_string()),
            }
            if let Some(hello) = c.replica.hello() {
                c.send(&hello);
                c.push();
            }
            if welcome || delivery {
                c.push();
            }
            c.storage_failed = save_replica(&c.replica).is_err();
        });
        if let Some(ticket) = ticket {
            crate::attachments::on_ticket(core, revision, ticket);
        }
        if welcome && core.with_value(|c| c.replica.is_ready()) {
            crate::attachments::on_welcome(core, revision);
        }
        if reload && let Some(w) = web_sys::window() {
            let _ = w.location().reload();
        }
        revision.update(|r| *r += 1);
    });
    let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |_| {
        if !current() {
            return;
        }
        core.update_value(|c| {
            c.connection = Connection::Offline;
            c.socket = None;
        });
        revision.update(|r| *r += 1);
        schedule_reconnect(core, revision);
    });
    socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    // The callbacks live as long as the socket; one set per connection attempt.
    on_open.forget();
    on_message.forget();
    on_close.forget();
    core.update_value(|c| {
        c.connection = Connection::Connecting;
        c.socket = Some(socket);
    });
    revision.update(|r| *r += 1);
}

/// Closes the connection for good (the device view is closed).
pub fn disconnect(core: Handle) {
    core.update_value(|c| {
        c.stopped = true;
        if let Some(socket) = c.socket.take() {
            let _ = socket.close();
        }
    });
}

// [impl->dsn~device-revocation~1]
/// Asks the server for the devices the user may see; the answer lands in `Core::devices`.
pub fn list_devices(core: Handle) {
    core.with_value(|c| c.send(&ClientMessage::ListDevices));
}

// [impl->dsn~device-revocation~1]
/// Revokes a device. The server cuts it off and sends the new list; revoking this device
/// itself wipes it.
pub fn revoke_device(core: Handle, device: DeviceId) {
    core.update_value(|c| {
        c.revoking = Some(device);
        c.send(&ClientMessage::RevokeDevice(device));
    });
}

// [impl->dsn~incident-devices~1]
/// Asks the server for the devices used in the open incident; the answer lands in
/// `Core::incident_devices`.
pub fn list_incident_devices(core: Handle) {
    core.with_value(|c| {
        if c.welcomed
            && let Some(incident) = c.incident.clone()
        {
            c.send(&ClientMessage::ListIncidentDevices(incident));
        }
    });
}

// [impl->dsn~incident-devices~1]
/// Blocks a device used in the open incident. The server revokes it and sends the new
/// list.
pub fn block_device(core: Handle, device: DeviceId) {
    core.update_value(|c| {
        if let Some(incident) = c.incident.clone() {
            c.revoking = Some(device);
            c.send(&ClientMessage::BlockDevice(
                ordo_sync::message::DeviceBlock { incident, device },
            ));
        }
    });
}

/// A short, readable form of a device ID: its last six characters (the random part).
pub fn short_device(device: &DeviceId) -> String {
    let id = device.ulid().to_string();
    id[id.len() - 6..].to_owned()
}

// [impl->dsn~connection-liveness~2]
/// Watches the line every few seconds: after a quiet spell it pings the server; after a
/// long one, or a connection attempt that hangs for a shorter while, it gives the
/// connection up and connects anew. A vanished network (a tablet out of the Wi-Fi) often leaves the WebSocket open.
fn watch_line(core: Handle, revision: RwSignal<u64>) {
    let start = core
        .try_update_value(|c| !std::mem::replace(&mut c.watching, true))
        .unwrap_or(false);
    if !start {
        return;
    }
    let check = Closure::<dyn FnMut()>::new(move || {
        let Some(dead) = core.try_update_value(|c| {
            if c.stopped || c.revoked || c.socket.is_none() {
                return false;
            }
            let quiet = now_ms().saturating_sub(c.heard_ms);
            let waiting = c.connection == Connection::Connecting;
            if (waiting && quiet > ATTEMPT_DEAD_AFTER_MS) || (c.welcomed && quiet > DEAD_AFTER_MS) {
                // Give it up: its late events are ignored, a new attempt follows.
                c.generation += 1;
                if let Some(socket) = c.socket.take() {
                    let _ = socket.close();
                }
                c.connection = Connection::Offline;
                return true;
            }
            if quiet > PING_AFTER_MS && c.welcomed && c.connection == Connection::Online {
                c.send(&ClientMessage::Ping);
            }
            false
        }) else {
            return;
        };
        if dead {
            revision.update(|r| *r += 1);
            schedule_reconnect(core, revision);
        }
    });
    if let Some(window) = web_sys::window() {
        let _ = window.set_interval_with_callback_and_timeout_and_arguments_0(
            check.as_ref().unchecked_ref(),
            WATCH_EVERY_MS,
        );
    }
    check.forget();
}

fn schedule_reconnect(core: Handle, revision: RwSignal<u64>) {
    let now = core
        .try_update_value(|c| std::mem::take(&mut c.reconnect_now))
        .unwrap_or(false);
    let retry = Closure::once_into_js(move || connect(core, revision));
    if let Some(window) = web_sys::window() {
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
            retry.unchecked_ref(),
            if now { 0 } else { RECONNECT_MS },
        );
    }
}

// [impl->dsn~reports~5]
/// Registers a patient: stored locally at once, sent when connected. From a patient
/// Auftrag (`case`: the Auftrag and the unit whose crew takes the patient over, REP-3) the
/// record names it, and the incident command learns that it has a patient, without tag or
/// category.
pub fn register(
    core: Handle,
    revision: RwSignal<u64>,
    tag: &str,
    category: TriageCategory,
    holder: &patients::Holder,
    case: Option<(&str, &str)>,
) -> Result<(), String> {
    let payload = Registered {
        tag: tag.to_owned(),
        category,
        aid_station: holder.aid_station().unwrap_or_default().to_owned(),
        algorithm: triage_algorithm(),
        unit: holder.unit().map(str::to_owned),
        task: case.map(|(task, _)| task.to_owned()),
    }
    .encode()
    .map_err(|e| e.to_string())?;
    let announcement = text::registered(tag, category, &holder_name(core, holder));
    record(
        core,
        revision,
        patients::kinds::REGISTERED,
        &payload,
        announcement,
    )?;
    let Some((task, unit)) = case else {
        return Ok(());
    };
    let taken = ordo_tasks::PatientRegistered {
        task: task.to_owned(),
        unit: unit.to_owned(),
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        ordo_tasks::kinds::PATIENT_REGISTERED,
        &taken,
        text::task_patient_taken().to_owned(),
    )
}

// [impl->dsn~guest-access~4]
/// Asks for a guest of the chosen incident, or with `guest` a new code for one, whose access
/// ends at `until` (ADR-0077); `tag` comes back with the answer.
pub fn create_guest(core: Handle, guest: Option<UserId>, until: u64, tag: &str, name: &str) {
    core.with_value(|c| {
        if let Some(incident) = c.incident.clone() {
            c.send(&ClientMessage::CreateGuest(
                ordo_sync::message::GuestRequest {
                    incident,
                    guest,
                    until,
                    name: Some(name.trim().to_owned()).filter(|n| !n.is_empty()),
                    tag: tag.to_owned(),
                },
            ));
        }
    });
}

/// Sets when a guest's access ends, e.g. at their end of duty (ADR-0077).
pub fn set_guest_access(core: Handle, guest: UserId, until: u64) {
    core.with_value(|c| {
        if let Some(incident) = c.incident.clone() {
            c.send(&ClientMessage::SetGuestAccess(
                ordo_sync::message::GuestAccess {
                    incident,
                    guest,
                    until,
                },
            ));
        }
    });
}

/// Sets (or, with `None`, removes) a patient's transport priority.
pub fn set_transport_priority(
    core: Handle,
    revision: RwSignal<u64>,
    tag: &str,
    level: Option<String>,
) -> Result<(), String> {
    let announcement = text::priority_changed(tag, level.is_some());
    let payload = patients::TransportPrioritySet {
        tag: tag.to_owned(),
        level,
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::TRANSPORT_PRIORITY,
        &payload,
        announcement,
    )
}

/// Re-triages a patient.
pub fn retriage(
    core: Handle,
    revision: RwSignal<u64>,
    tag: &str,
    category: TriageCategory,
) -> Result<(), String> {
    let payload = Retriaged {
        tag: tag.to_owned(),
        category,
        algorithm: triage_algorithm(),
    }
    .encode()
    .map_err(|e| e.to_string())?;
    let announcement = text::retriaged(tag, category);
    record(
        core,
        revision,
        patients::kinds::RETRIAGED,
        &payload,
        announcement,
    )
}

/// Sets up an aid station (UHS-1).
pub fn create_aid_station(
    core: Handle,
    revision: RwSignal<u64>,
    name: &str,
    capacity: u32,
) -> Result<(), String> {
    let id = new_ulid().ok_or(crate::text::no_random())?;
    let aid_station = format!("aid-station-{id}");
    let payload = AidStationCreated {
        id: aid_station.clone(),
        name: name.to_owned(),
        kind: AidStationKind::AidStation,
        capacity,
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::AID_STATION_CREATED,
        &payload,
        text::aid_station_created(name),
    )?;
    // One numbered treatment place per patient it can take; changeable later.
    set_places(core, revision, &aid_station, capacity)
}

// [impl->dsn~treatment-places~3]
/// Sets the number of treatment places of a unit: places 1..=`count`, keeping the labels
/// of existing ones.
pub fn set_places(
    core: Handle,
    revision: RwSignal<u64>,
    aid_station: &str,
    count: u32,
) -> Result<(), String> {
    let existing = core
        .with_value(|c| patients::places(&c.events(patients::AID_STATION_COMPARTMENT)))
        .remove(aid_station)
        .unwrap_or_default();
    let places = (1..=count)
        .map(|i| {
            let id = format!("p{i}");
            existing
                .iter()
                .find(|p| p.id == id)
                .cloned()
                .unwrap_or(patients::Place {
                    label: text::place_label(i),
                    id,
                    category: None,
                })
        })
        .collect();
    let payload = patients::PlacesSet {
        aid_station: aid_station.to_owned(),
        places,
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::AID_STATION_PLACES,
        &payload,
        text::places_set(count),
    )
}

// [impl->dsn~uhs-capacity-by-category~2]
/// Sets a unit's treatment places from its capacity per triage category (UHS-13) within
/// its whole capacity `total`: places kept for each category, the rest for any; existing
/// ones keep their labels and patients.
pub fn set_category_places(
    core: Handle,
    revision: RwSignal<u64>,
    aid_station: &str,
    capacities: &std::collections::BTreeMap<ordo_contracts::TriageCategory, u32>,
    total: u32,
) -> Result<(), String> {
    let existing = core
        .with_value(|c| patients::places(&c.events(patients::AID_STATION_COMPARTMENT)))
        .remove(aid_station)
        .unwrap_or_default();
    let places = patients::places_by_category(
        capacities,
        total,
        &existing,
        text::category_place_label,
        text::place_label,
    );
    if places == existing {
        return Ok(());
    }
    let count = u32::try_from(places.len()).unwrap_or(u32::MAX);
    let payload = patients::PlacesSet {
        aid_station: aid_station.to_owned(),
        places,
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::AID_STATION_PLACES,
        &payload,
        text::places_set(count),
    )
}

/// Assigns a patient to a treatment place of their unit (or releases them).
pub fn assign_place(
    core: Handle,
    revision: RwSignal<u64>,
    tag: &str,
    place: Option<String>,
    label: Option<&str>,
) -> Result<(), String> {
    let payload = patients::PlaceAssigned {
        tag: tag.to_owned(),
        place,
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::PLACE_ASSIGNED,
        &payload,
        text::place_assigned(tag, label),
    )
}

// [impl->dsn~uhs-discharge~1]
/// Discharges a patient from their unit (UHS-3).
pub fn discharge(
    core: Handle,
    revision: RwSignal<u64>,
    discharge: &patients::Discharged,
) -> Result<(), String> {
    let payload = discharge.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::DISCHARGED,
        &payload,
        text::discharged(&discharge.tag, discharge.outcome),
    )
}

/// Readmits a discharged patient to their unit.
pub fn readmit(core: Handle, revision: RwSignal<u64>, tag: &str) -> Result<(), String> {
    let payload = patients::Readmitted {
        tag: tag.to_owned(),
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::READMITTED,
        &payload,
        text::readmitted(tag),
    )
}

// [impl->dsn~command-structure~2]
/// Creates a position of the command structure (CMD-1) with a new ID.
pub fn create_position(
    core: Handle,
    revision: RwSignal<u64>,
    position: ordo_command::PositionCreated,
) -> Result<(), String> {
    let id = new_ulid().ok_or(crate::text::no_random())?;
    let position = ordo_command::PositionCreated {
        position: id.to_string(),
        ..position
    };
    let payload = position.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        ordo_command::kinds::POSITION_CREATED,
        &payload,
        text::position_created(&position.name),
    )
}

/// Records another event of the command structure: leader, closing, assignment.
pub fn command_event(
    core: Handle,
    revision: RwSignal<u64>,
    kind: EventKind,
    payload: &[u8],
) -> Result<(), String> {
    record(
        core,
        revision,
        kind,
        payload,
        text::structure_saved().to_owned(),
    )
}

// [impl->dsn~helper-register~4]
/// Registers a helper or changes their fields (HELP-1), in the compartment `people`.
pub fn helper_event(
    core: Handle,
    revision: RwSignal<u64>,
    registration: bool,
    change: &ordo_helpers::HelperChange,
    name: &str,
) -> Result<(), String> {
    let payload = change.encode().map_err(|e| e.to_string())?;
    let kind = if registration {
        ordo_helpers::kinds::REGISTERED
    } else {
        ordo_helpers::kinds::UPDATED
    };
    record(core, revision, kind, &payload, text::helper_saved(name))
}

/// Whether the chosen incident's stream `compartment` was granted to this device.
pub fn granted(core: Handle, compartment: &str) -> bool {
    core.with_value(|c| {
        c.incident
            .as_ref()
            .is_some_and(|i| c.replica.is_granted(i, compartment))
    })
}

// [impl->dsn~situation-map~5]
/// Records an event of the situation map: an object placed or removed (MAP-1).
pub fn map_event(
    core: Handle,
    revision: RwSignal<u64>,
    kind: EventKind,
    payload: &[u8],
) -> Result<(), String> {
    record(
        core,
        revision,
        kind,
        payload,
        text::map_saved_label().to_owned(),
    )
}

// [impl->dsn~tasks~9]
/// Gives a task or records a report as an Auftrag (TASK-1, REP-1): a new ID, then the event
/// in the shared incident compartment. Returns the ID.
pub fn give_task(
    core: Handle,
    revision: RwSignal<u64>,
    task: ordo_tasks::TaskGiven,
) -> Result<String, String> {
    let id = new_ulid().ok_or(crate::text::no_random())?.to_string();
    let task = ordo_tasks::TaskGiven {
        task: id.clone(),
        ..task
    };
    task.check().map_err(|e| e.to_string())?;
    let payload = task.encode().map_err(|e| e.to_string())?;
    let announcement = match (&task.unit, &task.place) {
        (Some(unit), _) => text::task_given(unit),
        (None, Some(place)) if task.kind.is_some() => text::task_recorded(place),
        _ => text::task_given_label().to_owned(),
    };
    record(
        core,
        revision,
        ordo_tasks::kinds::GIVEN,
        &payload,
        announcement,
    )?;
    Ok(id)
}

// [impl->dsn~tasks~9]
/// Adds a unit to an open Auftrag (REP-2, ADR-0085).
pub fn assign_task(
    core: Handle,
    revision: RwSignal<u64>,
    assigned: &ordo_tasks::TaskAssigned,
) -> Result<(), String> {
    let payload = assigned.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        ordo_tasks::kinds::ASSIGNED,
        &payload,
        text::task_given(&assigned.unit),
    )
}

/// Moves a task on or sets a new follow-up time (TASK-2, TASK-4).
pub fn update_task(
    core: Handle,
    revision: RwSignal<u64>,
    update: &ordo_tasks::TaskUpdated,
) -> Result<(), String> {
    let payload = update.encode().map_err(|e| e.to_string())?;
    let announcement = update.status.map_or_else(
        || text::follow_up_later_done().to_owned(),
        text::task_status_set,
    );
    record(
        core,
        revision,
        ordo_tasks::kinds::UPDATED,
        &payload,
        announcement,
    )
}

// [impl->dsn~uhs-details~4]
/// Changes the location, capacity or staff of an aid station (UHS-1).
pub fn update_aid_station(
    core: Handle,
    revision: RwSignal<u64>,
    update: &patients::AidStationUpdated,
) -> Result<(), String> {
    let payload = update.encode().map_err(|e| e.to_string())?;
    let name = aid_station_name(core, &update.id);
    record(
        core,
        revision,
        patients::kinds::AID_STATION_UPDATED,
        &payload,
        text::aid_station_updated(&name),
    )
}

// [impl->dsn~uhs-closing~1]
/// Closes a UHS (UHS-17); the app offers it only while the UHS holds no patients.
pub fn close_aid_station(core: Handle, revision: RwSignal<u64>, id: &str) -> Result<(), String> {
    let payload = patients::AidStationClosed { id: id.to_owned() }
        .encode()
        .map_err(|e| e.to_string())?;
    let name = aid_station_name(core, id);
    record(
        core,
        revision,
        patients::kinds::AID_STATION_CLOSED,
        &payload,
        text::aid_station_closed(&name),
    )
}

/// Adds a unit (vehicle, team, other resource) to the incident (UNIT-1).
pub fn add_unit(core: Handle, revision: RwSignal<u64>, unit: UnitAdded) -> Result<(), String> {
    let payload = unit.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        units::kinds::ADDED,
        &payload,
        text::unit_added(&unit.unit),
    )
}

// [impl->dsn~unit-register~3]
/// Releases a unit from the incident (UNIT-6); it stays in the history.
pub fn release_unit(core: Handle, revision: RwSignal<u64>, unit: &str) -> Result<(), String> {
    let payload = units::Released {
        unit: unit.to_owned(),
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        units::kinds::RELEASED,
        &payload,
        text::unit_released(unit),
    )
}

/// Sets the whole crew of a unit (UNIT-5).
pub fn set_crew(
    core: Handle,
    revision: RwSignal<u64>,
    unit: &str,
    members: Vec<units::CrewMember>,
) -> Result<(), String> {
    let payload = units::CrewSet {
        unit: unit.to_owned(),
        members,
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        units::kinds::CREW_SET,
        &payload,
        text::crew_set(unit),
    )
}

/// Asks for the state of the incident's map region (MAP-8).
pub fn get_map_region(core: Handle) {
    core.with_value(|c| {
        if let Some(incident) = c.incident.clone() {
            c.send(&ClientMessage::GetMapRegion(incident));
        }
    });
}

/// The incident's ULID and the ticket to read its map region, if the server gave one.
pub fn map_ticket(core: Handle) -> Option<(String, String)> {
    core.with_value(|c| {
        let incident = c.incident.as_ref()?.ulid().to_string();
        Some((incident, c.map_ticket.clone()?))
    })
}

/// The incident's ULID, which names its map region (also the device's offline copy).
pub fn incident_ulid(core: Handle) -> Option<String> {
    core.with_value(|c| c.incident.as_ref().map(|i| i.ulid().to_string()))
}

/// Asks for the organisation roles (ORG-9).
pub fn get_organisation_roles(core: Handle) {
    core.with_value(|c| c.send(&ClientMessage::GetOrganisationRoles));
}

/// Asks for the local login accounts (ORG-10).
pub fn get_accounts(core: Handle) {
    core.with_value(|c| c.send(&ClientMessage::GetAccounts));
}

// [impl->dsn~login-providers~1]
/// Sends a login provider message (ORG-11): asks for the providers, tests, saves or
/// deletes one.
pub fn login_providers(core: Handle, message: ClientMessage) {
    core.with_value(|c| c.send(&message));
}

/// Creates, resets or deletes a local login account (ORG-10).
pub fn change_account(core: Handle, change: ordo_sync::message::AccountChange) {
    core.with_value(|c| c.send(&ClientMessage::ChangeAccount(change)));
}

/// Grants or withdraws an organisation role (ORG-9).
pub fn set_organisation_role(core: Handle, change: ordo_sync::message::OrganisationRoleChange) {
    core.with_value(|c| c.send(&ClientMessage::SetOrganisationRole(change)));
}

/// The start of the day after a local date as a `date` input gives it (`YYYY-MM-DD`): a
/// role valid until that date counts through its end.
pub fn end_of_day_ms(date: &str) -> Option<u64> {
    let date = date.trim();
    if date.len() != 10 {
        return None;
    }
    local_time_ms(&format!("{date}T23:59:59.999")).map(|ms| ms + 1)
}

/// Asks the server to cut a new area of the incident's map region around a centre, with
/// the place's name if one was chosen (MAP-8, ADR-0057, ADR-0062, ADR-0121).
pub fn cut_map_region(
    core: Handle,
    area: ordo_sync::message::MapRegionRequest,
    label: Option<String>,
) {
    core.with_value(|c| {
        if let Some(incident) = c.incident.clone() {
            c.send(&ClientMessage::CutMapRegion(
                ordo_sync::message::MapRegionCut {
                    incident,
                    area,
                    label,
                },
            ));
        }
    });
}

/// Asks the server to remove one area of the incident's map region (ADR-0121).
pub fn remove_map_area(core: Handle, area: &str) {
    core.with_value(|c| {
        if let Some(incident) = c.incident.clone() {
            c.send(&ClientMessage::RemoveMapArea(
                ordo_sync::message::MapAreaRemoval {
                    incident,
                    area: area.to_owned(),
                },
            ));
        }
    });
}

// [impl->dsn~address-search~1]
/// Searches an address for the incident's map (ADR-0066); `false` without connection.
/// The answer arrives as [`Core::geocoded`].
pub fn geocode(core: Handle, query: &str) -> bool {
    core.with_value(|c| {
        let Some(incident) = c.incident.clone() else {
            return false;
        };
        if c.connection != Connection::Online {
            return false;
        }
        c.send(&ClientMessage::Geocode(
            ordo_sync::message::GeocodeRequest {
                incident,
                query: query.to_owned(),
            },
        ));
        true
    })
}

/// A text as part of an element ID: letters and digits, the rest as `-`.
pub fn slug(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

/// Sets the status of a unit, recording which status it replaces (lost-update detection).
pub fn set_status(
    core: Handle,
    revision: RwSignal<u64>,
    unit: &str,
    status: &str,
) -> Result<(), String> {
    let replaces = core.with_value(|c| {
        let events = c.events(units::COMPARTMENT);
        UnitRegister::from_events(&events)
            .units
            .get(unit)
            .and_then(|u| u.status.as_ref().map(|s| s.since))
    });
    let payload = StatusChanged {
        unit: unit.to_owned(),
        status: status.to_owned(),
        replaces,
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        units::kinds::STATUS_CHANGED,
        &payload,
        text::status_set(unit, status),
    )?;
    follow_transport(core, revision, unit, status)
}

// [impl->dsn~transport-request~3]
/// Moves the unit's open transport on when its new status is one of the transport's next
/// steps (ADR-0098), so the unit's status and the transport never disagree, wherever the
/// status is set.
fn follow_transport(
    core: Handle,
    revision: RwSignal<u64>,
    unit: &str,
    status: &str,
) -> Result<(), String> {
    let catalogue = &*crate::med::transports::CATALOGUE;
    let step = core.with_value(|c| {
        transport::TransportBoard::from_events(&c.events(transport::COMPARTMENT))
            .transports
            .into_values()
            .filter(|t| t.status.is_open() && t.unit.as_deref() == Some(unit))
            .find_map(|t| {
                catalogue
                    .step_for(&t, status)
                    .map(|s| (t.request.request, s))
            })
    });
    let Some((request, to)) = step else {
        return Ok(());
    };
    update_transport(
        core,
        revision,
        &transport::TransportUpdated {
            request,
            status: to,
            unit: None,
            destination: None,
            hospital: None,
            status_code: Some(status.to_owned()),
        },
    )
}

// [impl->dsn~transport-request~3]
/// Requests a transport for a patient (TRANS-1): the request without patient data in the
/// shared incident compartment, the patient it is for in `med.clinical`.
pub fn request_transport(
    core: Handle,
    revision: RwSignal<u64>,
    tag: &str,
    request: transport::TransportRequested,
) -> Result<(), String> {
    let id = new_ulid().ok_or(crate::text::no_random())?;
    let request = transport::TransportRequested {
        request: id.to_string(),
        ..request
    };
    let link = transport::TransportLinked {
        tag: tag.to_owned(),
        request: request.request.clone(),
    }
    .encode()
    .map_err(|e| e.to_string())?;
    let payload = request.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        transport::kinds::REQUESTED,
        &payload,
        String::new(),
    )?;
    record(
        core,
        revision,
        patients::kinds::TRANSPORT_LINKED,
        &link,
        text::transport_requested(tag),
    )
}

/// Assigns a transport or moves its status on (TRANS-3).
pub fn update_transport(
    core: Handle,
    revision: RwSignal<u64>,
    update: &transport::TransportUpdated,
) -> Result<(), String> {
    let payload = update.encode().map_err(|e| e.to_string())?;
    // A step by the unit's status is announced as it (ADR-0098), a destination as it.
    let announced = match (&update.status_code, &update.destination, &update.unit) {
        (Some(code), _, _) => crate::text::transport_status_set_to(crate::text::status_label(code)),
        (None, Some(d), None) => {
            crate::text::transport_status_set_to(crate::med::text::destination_set(d))
        }
        _ => text::transport_status_set(update.status),
    };
    record(
        core,
        revision,
        transport::kinds::UPDATED,
        &payload,
        announced,
    )
}

// [impl->dsn~hospital-list~2]
/// Adds a hospital to the list (an empty ID makes a new one) or replaces its entry.
pub fn set_hospital(
    core: Handle,
    revision: RwSignal<u64>,
    entry: hospitals::HospitalSet,
) -> Result<(), String> {
    let entry = if entry.hospital.is_empty() {
        let id = new_ulid().ok_or(crate::text::no_random())?;
        hospitals::HospitalSet {
            hospital: id.to_string(),
            ..entry
        }
    } else {
        entry
    };
    let payload = entry.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        hospitals::kinds::SET,
        &payload,
        text::hospital_saved(&entry.name),
    )
}

/// Enters a hospital's current capacity.
pub fn set_capacity(
    core: Handle,
    revision: RwSignal<u64>,
    capacity: &hospitals::CapacitySet,
    name: &str,
) -> Result<(), String> {
    let payload = capacity.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        hospitals::kinds::CAPACITY_SET,
        &payload,
        text::capacity_saved(name),
    )
}

// [impl->dsn~medical-orders~2]
/// Gives a medical order (ORDER-1). The server accepts it only from roles that may give
/// orders (ORDER-3).
pub fn give_order(
    core: Handle,
    revision: RwSignal<u64>,
    order: orders::OrderGiven,
) -> Result<(), String> {
    let id = new_ulid().ok_or(crate::text::no_random())?;
    let order = orders::OrderGiven {
        order: id.to_string(),
        ..order
    };
    let payload = order.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        orders::kinds::GIVEN,
        &payload,
        text::order_given(&order.tag),
    )
}

// [impl->dsn~recorded-orders~1]
/// Records an order given by voice, radio, phone or telemedicine (ORDER-6); every crew
/// role may.
pub fn record_order(
    core: Handle,
    revision: RwSignal<u64>,
    order: orders::OrderRecorded,
) -> Result<(), String> {
    let id = new_ulid().ok_or(crate::text::no_random())?;
    let order = orders::OrderRecorded {
        order: id.to_string(),
        ..order
    };
    let payload = order.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        orders::kinds::RECORDED,
        &payload,
        text::order_recorded(&order.tag),
    )
}

// [impl->dsn~recorded-orders~1]
/// Confirms a recorded order as the person who gave it; the server accepts it only from
/// roles that give orders.
pub fn confirm_order(core: Handle, revision: RwSignal<u64>, order: &str) -> Result<(), String> {
    let payload = orders::OrderConfirmed {
        order: order.to_owned(),
    }
    .encode()
    .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        orders::kinds::CONFIRMED,
        &payload,
        text::order_confirmed_said().to_owned(),
    )
}

/// Acknowledges, completes or withdraws an order (ORDER-2).
pub fn update_order(
    core: Handle,
    revision: RwSignal<u64>,
    update: &orders::OrderUpdated,
) -> Result<(), String> {
    let payload = update.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        orders::kinds::UPDATED,
        &payload,
        text::order_status_set(update.status),
    )
}

// [impl->dsn~patient-care-record~1]
/// Records values of one ePCR form for a patient (EPCR-1, EPCR-3). `replaces` names the
/// entry a correction replaces (EPCR-4).
pub fn record_entry(
    core: Handle,
    revision: RwSignal<u64>,
    entry: &record::EntryRecorded,
    announcement: String,
) -> Result<(), String> {
    let payload = entry.encode().map_err(|e| e.to_string())?;
    self::record(
        core,
        revision,
        patients::kinds::EPCR_ENTRY,
        &payload,
        announcement,
    )
}

// [impl->dsn~patient-photo~3]
/// Records a photo of a patient: the preview inside the event, the full photo encrypted
/// with its own key as an attachment, kept on the device and queued for upload.
pub fn add_photo(
    core: Handle,
    revision: RwSignal<u64>,
    tag: &str,
    full: &[u8],
    preview: Vec<u8>,
) -> Result<(), String> {
    let mut key = [0u8; 32];
    let mut nonce = [0u8; 24];
    crate::vault::fill(&mut key)?;
    crate::vault::fill(&mut nonce)?;
    let (reference, data) = ordo_crypto::attachment::seal(key, nonce, "image/jpeg", full);
    let photo = record::PhotoAttached {
        tag: tag.to_owned(),
        preview_type: "image/jpeg".to_owned(),
        preview,
        photo: reference.clone(),
    };
    let payload = photo.encode()?;
    let incident = core
        .with_value(|c| c.incident.clone())
        .ok_or(crate::text::no_incident_chosen())?;
    let compartment = patients::COMPARTMENT
        .parse::<ordo_core::CompartmentId>()
        .map_err(|e| e.to_string())?;
    self::record(
        core,
        revision,
        patients::kinds::PHOTO_ATTACHED,
        &payload,
        text::photo_added(tag),
    )?;
    crate::attachments::add(core, incident, compartment, &reference, data);
    revision.update(|r| *r += 1);
    Ok(())
}

// [impl->dsn~patient-photo~3]
/// Takes a photo off a patient's record (the attaching event stays).
pub fn remove_photo(
    core: Handle,
    revision: RwSignal<u64>,
    tag: &str,
    photo: &str,
) -> Result<(), String> {
    let payload = record::PhotoRemoved {
        tag: tag.to_owned(),
        photo: photo.to_owned(),
    }
    .encode()?;
    self::record(
        core,
        revision,
        patients::kinds::PHOTO_REMOVED,
        &payload,
        text::photo_removed(tag),
    )
}

// [impl->dsn~patient-photo~3]
/// Puts a removed photo back (undo, icon rules): attaches it again as a new event with the
/// payload it was first attached with; the photo itself stays where it was stored.
pub fn restore_photo(
    core: Handle,
    revision: RwSignal<u64>,
    tag: &str,
    photo: &str,
) -> Result<(), String> {
    let (payload, schema) = core
        .with_value(|c| {
            c.events(patients::COMPARTMENT)
                .iter()
                .find(|e| {
                    e.body.event_type.as_str() == record::PHOTO_ATTACHED
                        && e.body.id.to_string() == photo
                })
                .map(|e| (e.payload.clone(), e.body.schema_version))
        })
        .ok_or(crate::text::photo_not_found())?;
    if schema != 1 {
        return Err(crate::text::photo_other_version().into());
    }
    self::record(
        core,
        revision,
        patients::kinds::PHOTO_ATTACHED,
        &payload,
        text::photo_restored(tag),
    )
}

/// Display name of a UHS by ID (the ID if unknown).
pub fn aid_station_name(core: Handle, id: &str) -> String {
    // The counts of the patients with units' crews (ADR-0087).
    if id.is_empty() {
        return text::with_units_label().to_owned();
    }
    core.with_value(|c| {
        let events = c.events(patients::AID_STATION_COMPARTMENT);
        patients::aid_station_list(&events)
            .into_iter()
            .find(|u| u.id == id)
            .map_or_else(|| id.to_owned(), |u| u.name)
    })
}

/// A patient's holder as people call it: the UHS's name, or the unit's call sign.
pub fn holder_name(core: Handle, holder: &patients::Holder) -> String {
    match holder {
        patients::Holder::AidStation(id) => aid_station_name(core, id),
        patients::Holder::Unit(unit) => unit.clone(),
    }
}

// [impl->dsn~patient-handover~1]
/// Hands a patient over (ADR-0087), with a new handover ID, and returns it.
pub fn hand_over(
    core: Handle,
    revision: RwSignal<u64>,
    mut handover: patients::HandedOver,
) -> Result<String, String> {
    handover.handover = new_ulid().ok_or(crate::text::no_random())?.to_string();
    let announcement = match (&handover.to, &handover.outside) {
        (_, Some(receiver)) => text::handed_outside(&handover.tag, receiver),
        (Some(to), None) => text::handed_over(&handover.tag, holder_name(core, to)),
        (None, None) => text::handed_over_quick(&handover.tag),
    };
    let payload = handover.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::HANDED_OVER,
        &payload,
        announcement,
    )?;
    Ok(handover.handover)
}

// [impl->dsn~unique-triage-tag~2]
/// Gives the patient of a later registration of a card its new card's number (ADR-0092).
pub fn retag(
    core: Handle,
    revision: RwSignal<u64>,
    change: &patients::retag::Retagged,
) -> Result<(), String> {
    let payload = change.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::RETAGGED,
        &payload,
        text::retagged(&change.tag, &change.new_tag),
    )
}

// [impl->dsn~patient-handover~1]
/// Takes a patient handed over, for `taken.holder` (or back).
pub fn take(core: Handle, revision: RwSignal<u64>, taken: &patients::Taken) -> Result<(), String> {
    let payload = taken.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        patients::kinds::TAKEN,
        &payload,
        text::taken(&taken.tag, holder_name(core, &taken.holder)),
    )
}

/// Records an event of `kind`, saves the replica, says `announcement` and sends it.
pub(crate) fn record(
    core: Handle,
    revision: RwSignal<u64>,
    kind: EventKind,
    payload: &[u8],
    announcement: String,
) -> Result<(), String> {
    let result = core
        .try_update_value(|c| {
            c.record_event(kind, payload)?;
            c.storage_failed = save_replica(&c.replica).is_err();
            c.announcement = announcement;
            c.push();
            Ok(())
        })
        .unwrap_or_else(|| Err(crate::text::app_state_unavailable().into()));
    revision.update(|r| *r += 1);
    result
}

/// The permissions the server decides per incident (Cedar actions on the incident's shared
/// compartment, `ordo.cedarschema`), as the app asks for them.
pub mod permission {
    /// The incident command's views (situation, dispatch, overview).
    pub const VIEW_SITUATION: &str = "view_situation";
    /// Units, UHS and their staff (ADR-0070, ADR-0086).
    pub const EDIT_UNITS: &str = ordo_med_patients::staff::EDIT_UNITS;
    /// Medical orders (ORDER-3).
    pub const GIVE_ORDERS: &str = "give_orders";
    /// Work at every UHS (ADR-0056).
    pub const ALL_AID_STATIONS: &str = ordo_med_patients::staff::ALL_AID_STATIONS;
    /// The map region and the situation map's objects (ADR-0062).
    pub const MANAGE_MAP: &str = "manage_map";
    /// Blocking the incident's devices (ORG-12).
    pub const BLOCK_DEVICES: &str = ordo_sync::BLOCK_DEVICES;
    /// A unit's crew workspace (ADR-0079).
    pub const CREW_WORK: &str = "crew_work";
}

/// Whether the person may `permission` in the chosen incident, following the roles as they
/// change.
pub fn permitted(core: Handle, revision: RwSignal<u64>, permission: &'static str) -> Memo<bool> {
    Memo::new(move |_| {
        revision.track();
        core.with_value(|c| c.may(permission))
    })
}

/// A new ULID: the time now and random bits.
pub(crate) fn new_ulid() -> Option<Ulid> {
    let mut random = [0u8; 16];
    crate::vault::fill(&mut random).ok()?;
    Ulid::from_parts(now_ms(), u128::from_be_bytes(random)).ok()
}

/// Asks the server for the profile pictures of `users` it has not sent yet (ADR-0047).
pub fn request_avatars(core: Handle, users: &[UserId]) {
    core.update_value(|c| {
        if !c.replica.is_ready() {
            return;
        }
        let missing: Vec<UserId> = users
            .iter()
            .filter(|u| !c.avatars.contains_key(*u) && !c.avatars_asked.contains(*u))
            .cloned()
            .collect();
        if !missing.is_empty() {
            c.avatars_asked.extend(missing.iter().cloned());
            c.send(&ClientMessage::GetAvatars(missing));
        }
    });
}

/// Sets (`Some`) or clears (`None`) the user's own display name (ORG-7).
pub fn set_name(core: Handle, name: Option<String>) {
    core.with_value(|c| c.send(&ClientMessage::SetName(name)));
}

/// Sets (`Some`) or removes (`None`) the user's own profile picture.
pub fn set_avatar(core: Handle, image: Option<Vec<u8>>) {
    core.with_value(|c| {
        c.send(&ClientMessage::SetAvatar(ordo_sync::message::AvatarImage {
            image,
        }));
    });
}

/// The role of an incident's command: may grant roles (default policies).
pub const COMMANDER: &str = "commander";

// [impl->dsn~incident-roles~1]
/// Asks the server for the incidents the user may open.
pub fn list_incidents(core: Handle) {
    core.with_value(|c| c.send(&ClientMessage::ListIncidents));
}

// [impl->dsn~person-suggestions~1]
/// Asks the server for the people it knows (answered only to those who grant roles).
pub fn list_people(core: Handle) {
    core.with_value(|c| c.send(&ClientMessage::ListPeople));
}

/// The people of the chosen incident's roster, the person using the device first.
pub fn incident_people(core: Handle) -> Vec<String> {
    core.with_value(|c| {
        let me = c.replica.user().to_string();
        let others = c
            .incident_info()
            .map(|i| i.roster.keys().map(ToString::to_string).collect::<Vec<_>>())
            .unwrap_or_default();
        std::iter::once(me.clone())
            .chain(others.into_iter().filter(|u| *u != me))
            .collect()
    })
}

/// Grants (or withdraws) `role` in the chosen incident to `user`.
pub fn change_role(
    core: Handle,
    revision: RwSignal<u64>,
    user: &str,
    role: &str,
    granted: bool,
) -> Result<(), String> {
    let user: UserId = user.trim().parse().map_err(|e| format!("{e}"))?;
    let payload = RoleChange {
        user: user.clone(),
        role: role.to_owned(),
    }
    .encode()
    .map_err(|e| e.to_string())?;
    let (kind, announcement) = if granted {
        (
            incidents::kinds::ROLE_GRANTED,
            text::role_granted(user.as_str(), role),
        )
    } else {
        (
            incidents::kinds::ROLE_WITHDRAWN,
            text::role_withdrawn(user.as_str(), role),
        )
    };
    record(core, revision, kind, &payload, announcement)
}

/// Changes the state of the chosen incident (planned, active, closed).
pub fn set_incident_state(
    core: Handle,
    revision: RwSignal<u64>,
    state: IncidentState,
) -> Result<(), String> {
    let payload = StateChanged { state }.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        incidents::kinds::STATE_CHANGED,
        &payload,
        text::incident_state_changed(state),
    )
}

// [impl->dsn~incident-details~1]
/// Records the incident's description and planned times.
pub fn set_incident_details(
    core: Handle,
    revision: RwSignal<u64>,
    details: &incidents::Details,
) -> Result<(), String> {
    if !details.check() {
        return Err(text::incident_times_invalid().to_owned());
    }
    let payload = details.encode().map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        incidents::kinds::DETAILS_CHANGED,
        &payload,
        text::incident_details_saved().to_owned(),
    )
}

/// Pauses or resumes the running incident.
pub fn set_incident_paused(
    core: Handle,
    revision: RwSignal<u64>,
    paused: bool,
) -> Result<(), String> {
    let payload = incidents::PauseChange { paused }
        .encode()
        .map_err(|e| e.to_string())?;
    record(
        core,
        revision,
        incidents::kinds::PAUSE_CHANGED,
        &payload,
        text::incident_paused(paused).to_owned(),
    )
}

/// The local date and time of a timestamp as a `datetime-local` input takes it,
/// `YYYY-MM-DDTHH:MM`.
pub fn local_input_time(ms: u64) -> String {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    format!(
        "{}-{:02}-{:02}T{}",
        date.get_full_year(),
        date.get_month() + 1,
        date.get_date(),
        clock(ms)
    )
}

/// A new incident ID on the server of `user`.
pub fn new_incident_id(server: &str) -> Option<String> {
    let server: ServerName = server.trim().parse().ok()?;
    let ulid = new_ulid()?;
    Some(IncidentId::new(ulid, &server).to_string())
}

/// The `incident` parameter of the page URL, for sharing an incident as a link.
pub fn incident_from_url() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search)
        .ok()?
        .get("incident")
}

// ---------------------------------------------------------------------------
// Pairing (ADR-0038)
// ---------------------------------------------------------------------------

const PENDING_KEY: &str = "ordo.pending";

// [impl->dsn~device-names~1]
/// A name for this device from its browser and system, e.g. "Firefox auf Android" (ORG-8).
pub fn suggested_device_name() -> String {
    let agent = web_sys::window()
        .and_then(|w| w.navigator().user_agent().ok())
        .unwrap_or_default();
    device_name_from(&agent)
}

/// The browser and system named by a user agent: "Firefox auf Android" in German.
fn device_name_from(agent: &str) -> String {
    let has = |s: &str| agent.contains(s);
    let browser = if has("Edg/") || has("EdgA/") || has("EdgiOS/") {
        "Edge"
    } else if has("Firefox/") || has("FxiOS/") {
        "Firefox"
    } else if has("Chrome/") || has("CriOS/") || has("Chromium/") {
        "Chrome"
    } else if has("Safari/") {
        "Safari"
    } else {
        "Browser"
    };
    let system = if has("iPad") {
        Some("iPad")
    } else if has("iPhone") {
        Some("iPhone")
    } else if has("Android") {
        Some("Android")
    } else if has("CrOS") {
        Some("ChromeOS")
    } else if has("Windows") {
        Some("Windows")
    } else if has("Mac OS X") || has("Macintosh") {
        Some("macOS")
    } else if has("Linux") {
        Some("Linux")
    } else {
        None
    };
    match system {
        Some(system) => crate::text::device_name_on(browser, system),
        None => browser.to_owned(),
    }
}

/// A device key made on this device, waiting for the login that registers it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDevice {
    /// Device ID (ULID).
    pub device: String,
    /// Ed25519 private key, 64 hex characters; it never leaves the device.
    pub private_key: String,
    /// The incident to open after pairing.
    pub incident: String,
}

impl PendingDevice {
    /// A new device ID and key pair.
    pub fn create(incident: &str) -> Option<Self> {
        let mut seed = [0u8; 32];
        crate::vault::fill(&mut seed).ok()?;
        let device = new_ulid()?;
        Some(Self {
            device: device.to_string(),
            private_key: to_hex(&seed),
            incident: incident.to_owned(),
        })
    }

    /// The public key, 64 hex characters, as the server registers it.
    pub fn public_key(&self) -> Option<String> {
        let seed: [u8; 32] = from_hex(&self.private_key)?;
        Some(to_hex(
            SigningKey::from_bytes(&seed).verifying_key().as_bytes(),
        ))
    }

    /// The finished pairing for `user`.
    pub fn paired(self, user: &str) -> Pairing {
        Pairing {
            user: user.to_owned(),
            device: self.device,
            private_key: self.private_key,
            incident: self.incident,
            plan: None,
        }
    }

    /// Keeps the pending device across the login's page change (encrypted).
    pub fn save(&self) {
        if let Ok(json) = serde_json::to_vec(self) {
            store(PENDING_KEY, &json);
        }
    }

    /// The pending device of a login that started on this device, removed from storage.
    pub fn take() -> Option<Self> {
        let json = load(PENDING_KEY);
        storage()?.remove_item(PENDING_KEY).ok()?;
        serde_json::from_slice(&json?).ok()
    }
}

// [impl->dsn~protocol-versions~2]
/// Headers for a request to the ORDO server: the HTTP API version the app speaks
/// (ADR-0052).
pub fn api_headers() -> Option<web_sys::Headers> {
    let headers = web_sys::Headers::new().ok()?;
    headers
        .set(
            ordo_sync::version::HTTP_HEADER,
            &ordo_sync::version::HTTP.max.to_string(),
        )
        .ok()?;
    Some(headers)
}

/// Sends a request to the ORDO server and reads a JSON answer.
pub async fn fetch_json(
    method: &str,
    url: &str,
    body: Option<&serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let init = web_sys::RequestInit::new();
    init.set_method(method);
    let headers = api_headers().ok_or("headers")?;
    if let Some(body) = body {
        let _ = headers.set("content-type", "application/json");
        init.set_body(&wasm_bindgen::JsValue::from_str(&body.to_string()));
    }
    init.set_headers(&headers);
    let request = web_sys::Request::new_with_str_and_init(url, &init).map_err(|_| "request")?;
    let window = web_sys::window().ok_or("window")?;
    let response: web_sys::Response =
        wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(|_| text::network_error().to_owned())?
            .dyn_into()
            .map_err(|_| "response")?;
    let text = wasm_bindgen_futures::JsFuture::from(response.text().map_err(|_| "body")?)
        .await
        .map_err(|_| "body")?
        .as_string()
        .unwrap_or_default();
    if !response.ok() {
        return Err(if text.is_empty() {
            format!("HTTP {}", response.status())
        } else {
            text
        });
    }
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Waits `ms` milliseconds (browser timer).
pub async fn sleep_ms(ms: i32) {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// A query parameter of the page URL.
pub fn url_param(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search)
        .ok()?
        .get(name)
}

/// Removes query parameters from the address bar (after a login returned).
pub fn clear_url_params() {
    if let Some(window) = web_sys::window()
        && let Ok(history) = window.history()
        && let Ok(path) = window.location().pathname()
    {
        let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&path));
    }
}

// ---------------------------------------------------------------------------
// Browser storage
// ---------------------------------------------------------------------------

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

// [impl->dsn~device-storage-encryption~1]
/// Stores an item encrypted (ADR-0041). Without an open vault nothing is stored: plain
/// text never reaches the device storage.
fn store(name: &str, bytes: &[u8]) -> bool {
    let (Some(storage), Some(text)) = (storage(), vault::encrypt(name, bytes)) else {
        return false;
    };
    storage.set_item(name, &text).is_ok()
}

// [impl->dsn~device-storage-encryption~1]
/// Loads an encrypted item. An item that cannot be decrypted (key replaced) is removed.
fn load(name: &str) -> Option<Vec<u8>> {
    let storage = storage()?;
    let text = storage.get_item(name).ok()??;
    let plain = vault::decrypt(name, &text);
    if plain.is_none() {
        let _ = storage.remove_item(name);
    }
    plain
}

/// Format of the stored pairing data, read before anything else (like `REPLICA_FORMAT`):
/// 2 since the first release. Data without a format or of format 1, from before it, is
/// removed and the device pairs again (ADR-0119).
const PAIRING_FORMAT: u32 = 2;

/// The format a stored pairing names; 0 if none.
fn pairing_format(json: &[u8]) -> Option<u32> {
    #[derive(Deserialize)]
    struct Format {
        #[serde(default)]
        format: u32,
    }
    serde_json::from_slice::<Format>(json)
        .ok()
        .map(|f| f.format)
}

/// Pairing data as stored: with its format.
fn encode_pairing(pairing: &Pairing) -> Option<Vec<u8>> {
    #[derive(Serialize)]
    struct Stored<'a> {
        format: u32,
        #[serde(flatten)]
        pairing: &'a Pairing,
    }
    serde_json::to_vec(&Stored {
        format: PAIRING_FORMAT,
        pairing,
    })
    .ok()
}

/// Stored pairing data of this version's format.
fn decode_pairing(json: &[u8]) -> Option<Pairing> {
    if pairing_format(json)? != PAIRING_FORMAT {
        return None;
    }
    serde_json::from_slice(json).ok()
}

// [impl->dsn~local-persistence~3]
/// Stops the start if the stored pairing was written by a newer version, so it is neither
/// taken for none nor overwritten by pairing again.
pub fn check_pairing() -> Result<(), String> {
    match load(PAIRING_KEY).and_then(|json| pairing_format(&json)) {
        Some(format) if format > PAIRING_FORMAT => Err(text::stored_state_unusable(
            ordo_sync::StoredStateError::Newer(format).to_string(),
        )),
        // Written before the first release (ADR-0119): removed, the device pairs again.
        Some(format) if format < PAIRING_FORMAT => {
            forget_device();
            Err(text::stored_before_release().to_owned())
        }
        _ => Ok(()),
    }
}

/// Saved pairing data (encrypted).
pub fn load_pairing() -> Option<Pairing> {
    decode_pairing(&load(PAIRING_KEY)?)
}

/// Saves pairing data (encrypted).
pub fn save_pairing(pairing: &Pairing) {
    if let Some(json) = encode_pairing(pairing) {
        store(PAIRING_KEY, &json);
    }
}

/// A per-device preference (e.g. the colour theme), not synchronised.
pub fn preference(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

/// Where the device keeps the triage algorithm the person uses (PAT-11).
const TRIAGE_ALGORITHM_KEY: &str = "ordo.triage-algorithm";

// [impl->dsn~triage-reference~1]
/// The triage algorithm the person chose on this device, recorded with every triage.
pub fn triage_algorithm() -> Option<String> {
    preference(TRIAGE_ALGORITHM_KEY).filter(|a| !a.is_empty())
}

/// Chooses (or, with an empty ID, clears) the triage algorithm on this device.
pub fn set_triage_algorithm(id: &str) {
    set_preference(TRIAGE_ALGORITHM_KEY, (!id.is_empty()).then_some(id));
}

/// The browser's languages, most wanted first.
pub fn browser_languages() -> Vec<String> {
    web_sys::window()
        .map(|w| {
            w.navigator()
                .languages()
                .iter()
                .filter_map(|l| l.as_string())
                .collect()
        })
        .unwrap_or_default()
}

// [impl->dsn~ui-texts~3]
/// Chooses the person's language (`None`: automatic, the browser's): kept on the device
/// and told to the server, marked unsent until the server confirms it, so a choice made
/// offline or lost in the reload is told on the next connection (ADR-0100).
pub fn set_language(core: Handle, language: Option<&str>) {
    set_preference(crate::i18n::PREFERENCE, language);
    set_preference(crate::i18n::UNSENT, Some("1"));
    core.with_value(|c| {
        if c.welcomed && c.online() {
            c.send(&ClientMessage::SetLanguage(language.map(str::to_owned)));
        }
    });
}

/// Saves or (with `None`) removes a per-device preference.
pub fn set_preference(key: &str, value: Option<&str>) {
    if let Some(storage) = storage() {
        let _ = match value {
            Some(value) => storage.set_item(key, value),
            None => storage.remove_item(key),
        };
    }
}

// [impl->dsn~device-storage-encryption~1]
/// Removes pairing and local data from this browser, and replaces the storage key, so
/// nothing left behind in the browser's files can be decrypted (crypto-shredding).
pub fn forget_device() {
    if let Some(storage) = storage() {
        let _ = storage.remove_item(PAIRING_KEY);
        let _ = storage.remove_item(REPLICA_KEY);
        let _ = storage.remove_item(PENDING_KEY);
        // [impl->dsn~ui-texts~3]
        // The next person starts in the browser's language.
        let _ = storage.remove_item(crate::i18n::PREFERENCE);
        let _ = storage.remove_item(crate::i18n::UNSENT);
    }
    crate::storage::clear();
    crate::attachments::clear();
    vault::shred();
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// [impl->dsn~local-persistence~3]
/// The saved replica: from the worker's storage (ADR-0034), else from `localStorage`, where
/// browsers without OPFS in workers keep it. A replica kept in `localStorage` before the
/// browser could use the worker moves there with the first write.
fn load_replica() -> Result<Option<ReplicaState>, ordo_sync::StoredStateError> {
    if crate::storage::active() {
        if let Some(state) = crate::storage::take_loaded()? {
            return Ok(Some(state));
        }
        let local = load_local_replica()?;
        if local.is_some() {
            crate::storage::after_first_write(|| {
                if let Some(s) = storage() {
                    let _ = s.remove_item(REPLICA_KEY);
                }
            });
        }
        return Ok(local);
    }
    load_local_replica()
}

/// The replica as kept in `localStorage` (encrypted), if any.
fn load_local_replica() -> Result<Option<ReplicaState>, ordo_sync::StoredStateError> {
    load(REPLICA_KEY).map_or(Ok(None), |bytes| ReplicaState::decode(&bytes).map(Some))
}

// [impl->dsn~local-persistence~3]
/// Saves the replica, encrypted. An error means the browser refused (storage full or
/// blocked); the caller shows it, because unsaved input would be lost on reload (UX-5).
fn save_replica(replica: &Replica) -> Result<(), ()> {
    if crate::storage::active() {
        return crate::storage::save(replica);
    }
    let bytes = message::encode(&replica.snapshot()).map_err(|_| ())?;
    if store(REPLICA_KEY, &bytes) {
        crate::storage::mark_saved();
        Ok(())
    } else {
        Err(())
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    js_sys::Date::now() as u64
}

/// Local time of day, `HH:MM`, of a timestamp in milliseconds.
pub fn clock(ms: u64) -> String {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    format!("{:02}:{:02}", date.get_hours(), date.get_minutes())
}

/// The timestamp in milliseconds of a local date and time as a `datetime-local` input
/// gives it (`YYYY-MM-DDTHH:MM`), or `None` if it is not one.
pub fn local_time_ms(value: &str) -> Option<u64> {
    // ECMAScript reads a date-time form without an offset as local time.
    let ms = js_sys::Date::new(&wasm_bindgen::JsValue::from_str(value)).get_time();
    (ms.is_finite() && ms >= 0.0).then_some(ms as u64)
}

/// The latest moment not after `now` (ms) at a local time of day `HH:MM`, as a `time`
/// input gives it: today, or yesterday for a time still to come (a report of 23:50 typed
/// in after midnight). `None` if it is not a time.
pub fn today_at(time: &str, now: u64) -> Option<u64> {
    let (h, m) = time.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    if h > 23 || m > 59 {
        return None;
    }
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(now as f64));
    let set = |date: &js_sys::Date| {
        date.set_milliseconds(0);
        date.set_seconds(0);
        date.set_minutes(m);
        date.set_hours(h)
    };
    let mut at = set(&date);
    if at > now as f64 {
        // The day before, by the calendar (not 24 hours: a day may have 23 or 25).
        date.set_date(date.get_date() - 1);
        at = set(&date);
    }
    (at.is_finite() && at >= 0.0).then_some(at as u64)
}

/// Local time of day with seconds, `HH:MM:SS` (incident log).
pub fn clock_seconds(ms: u64) -> String {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    format!("{}:{:02}", clock(ms), date.get_seconds())
}

/// Local date of a timestamp in milliseconds, as the language writes it ("22.11.2026").
pub fn date(ms: u64) -> String {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    crate::text::date_of(
        format!("{:02}", date.get_date()),
        format!("{:02}", date.get_month() + 1),
        date.get_full_year().to_string(),
    )
}

/// A timestamp in milliseconds as ISO 8601 in UTC, for `<time datetime>`.
pub fn iso_time(ms: u64) -> String {
    js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64))
        .to_iso_string()
        .into()
}

/// Local date and time of a timestamp in milliseconds ("22.11.2026, 09:36").
pub fn date_time(ms: u64) -> String {
    crate::text::date_time_of(date(ms), clock(ms))
}

// [impl->dsn~moments~2]
/// A local calendar day as a number that orders like the days (`YYYYMMDD`).
pub fn day_of(ms: u64) -> u32 {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    date.get_full_year() * 10_000 + (date.get_month() + 1) * 100 + date.get_date()
}

/// Before which entries of a list in time order a day mark stands (ADR-0114), given each
/// entry's day (`day_of`) in the list's order: before the first and wherever the day
/// changes, but nowhere if every entry is from `today`.
pub fn day_breaks(days: &[u32], today: u32) -> Vec<bool> {
    if days.iter().all(|d| *d == today) {
        return vec![false; days.len()];
    }
    days.iter()
        .enumerate()
        .map(|(i, d)| i == 0 || days[i - 1] != *d)
        .collect()
}

/// The entries of a list in time order, each with the moment of a day mark to stand
/// before it, if one does (`day_breaks`).
pub fn with_day_marks<T>(entries: Vec<T>, at: impl Fn(&T) -> u64) -> Vec<(Option<u64>, T)> {
    let days: Vec<u32> = entries.iter().map(|e| day_of(at(e))).collect();
    let breaks = day_breaks(&days, day_of(now_ms()));
    entries
        .into_iter()
        .zip(breaks)
        .map(|(e, mark)| (mark.then(|| at(&e)), e))
        .collect()
}

/// Of times in order (ms), those that carry their day where they are not in a list with
/// day marks, e.g. on the arrows of a chart: as `day_breaks` places the marks.
pub fn day_changes(times: &[u64]) -> std::collections::BTreeSet<u64> {
    let days: Vec<u32> = times.iter().map(|t| day_of(*t)).collect();
    times
        .iter()
        .zip(day_breaks(&days, day_of(now_ms())))
        .filter_map(|(t, b)| b.then_some(*t))
        .collect()
}

/// A time beside another one it belongs to (e.g. the order an entry documents): only the
/// time on the same day, else day and time (ADR-0114).
pub fn clock_beside(ms: u64, beside: u64) -> String {
    if day_of(ms) == day_of(beside) {
        clock(ms)
    } else {
        moment(ms)
    }
}

/// Day and month of a timestamp, short ("29.11."), with the year if it is not this year.
fn short_date(ms: u64) -> String {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    let this_year = js_sys::Date::new_0().get_full_year();
    if date.get_full_year() == this_year {
        crate::text::day_month_of(
            format!("{:02}", date.get_date()),
            format!("{:02}", date.get_month() + 1),
        )
    } else {
        self::date(ms)
    }
}

/// The words of a day mark: weekday and date ("Sa 29.11.").
pub fn day_label(ms: u64) -> String {
    let date = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms as f64));
    let weekday = match date.get_day() {
        0 => crate::text::weekday_sun(),
        1 => crate::text::weekday_mon(),
        2 => crate::text::weekday_tue(),
        3 => crate::text::weekday_wed(),
        4 => crate::text::weekday_thu(),
        5 => crate::text::weekday_fri(),
        _ => crate::text::weekday_sat(),
    };
    crate::text::day_mark_of(weekday, short_date(ms))
}

/// A moment that stands on its own, not in a list: always day and time ("29.11. 22:47"),
/// so it reads the same on every day (ADR-0114).
pub fn moment(ms: u64) -> String {
    crate::text::moment_of(short_date(ms), clock(ms))
}

/// The local date of a timestamp as ISO 8601 (`2026-11-29`), for a day mark's
/// `<time datetime>`.
pub fn iso_day(ms: u64) -> String {
    let day = day_of(ms);
    format!("{}-{:02}-{:02}", day / 10_000, day / 100 % 100, day % 100)
}

/// The current local time of day, `HH:MM`.
pub fn now_clock() -> String {
    clock(now_ms())
}

/// Randomness from the browser (Web Crypto).
/// Random numbers for the replica (event IDs, nonces of sealed events), which cannot
/// fail: without secure random numbers the app stops rather than seal with a nonce that
/// was not filled.
fn entropy(buffer: &mut [u8]) {
    if let Err(e) = crate::vault::fill(buffer) {
        panic!("{e}");
    }
}

fn sync_url() -> Option<String> {
    let location = web_sys::window()?.location();
    let scheme = if location.protocol().ok()? == "https:" {
        "wss"
    } else {
        "ws"
    };
    Some(format!("{scheme}://{}/sync", location.host().ok()?))
}

fn from_hex_vec(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    from_hex_vec(text)?.try_into().ok()
}

#[cfg(test)]
mod tests {
    // [utest->dsn~moments~2]
    #[test]
    fn day_marks_stand_where_the_day_changes_and_not_on_a_list_of_today() {
        use super::day_breaks;
        let (sat, sun) = (20261129, 20261130);
        // Across midnight, newest first: a mark before the first entry of each day.
        assert_eq!(
            day_breaks(&[sun, sun, sat, sat], sun),
            [true, false, true, false]
        );
        // All of today: no mark at all.
        assert_eq!(day_breaks(&[sun, sun], sun), [false, false]);
        // All of yesterday: one mark, so the day is never left to guess.
        assert_eq!(day_breaks(&[sat, sat], sun), [true, false]);
        assert!(day_breaks(&[], sun).is_empty());
    }

    // [utest->dsn~local-persistence~3]
    #[test]
    fn stored_pairing_names_its_format() {
        use super::*;
        let pairing = Pairing {
            user: "anna@ordo.example.org".into(),
            device: "01JC0000000000000000000000".into(),
            private_key: "00".repeat(32),
            incident: String::new(),
            plan: None,
        };
        let json = encode_pairing(&pairing).unwrap();
        assert_eq!(pairing_format(&json), Some(PAIRING_FORMAT));
        assert_eq!(decode_pairing(&json), Some(pairing.clone()));
        // Written before the first release, without a format: not read (ADR-0119).
        let old = serde_json::to_vec(&pairing).unwrap();
        assert_eq!(decode_pairing(&old), None);
        // Written by a newer version: not read.
        let mut newer: serde_json::Value = serde_json::from_slice(&json).unwrap();
        newer["format"] = (PAIRING_FORMAT + 1).into();
        let newer = serde_json::to_vec(&newer).unwrap();
        assert_eq!(pairing_format(&newer), Some(PAIRING_FORMAT + 1));
        assert_eq!(decode_pairing(&newer), None);
    }

    // [utest->dsn~device-names~1]
    #[test]
    fn a_device_is_named_after_its_browser_and_system() {
        for (agent, name) in [
            (
                "Mozilla/5.0 (Android 15; Mobile; rv:144.0) Gecko/144.0 Firefox/144.0",
                "Firefox auf Android",
            ),
            (
                "Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
                "Safari auf iPad",
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0",
                "Edge auf Windows",
            ),
            (
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36",
                "Chrome auf Linux",
            ),
            ("", "Browser"),
        ] {
            assert_eq!(super::device_name_from(agent), name, "{agent}");
        }
    }
}
