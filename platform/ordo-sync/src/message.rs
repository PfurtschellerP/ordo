//! Protocol messages between devices and the server (spec/sync/protocol.cddl).
//!
//! Messages are encoded as CBOR; enums use the externally tagged form `{"name": …}`.

use ordo_core::codec::{self, CodecError, fixed_bytes};
use ordo_core::{
    CompartmentId, DeviceId, EventId, IncidentId, KeyId, SequencedEvent, SignedEvent, UserId,
};
use serde::{Deserialize, Serialize};

/// From a device to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClientMessage {
    /// First message after connecting.
    Hello(Hello),
    /// Events from the device's outbox.
    Push(Vec<SignedEvent>),
    /// Asks for the paired devices: one's own, or all with permission `manage_devices`.
    ListDevices,
    /// Revokes a device (one's own, or any with permission `manage_devices`).
    RevokeDevice(DeviceId),
    /// Asks for the devices used in an incident (ORG-12; incident permission
    /// `block_devices`).
    ListIncidentDevices(IncidentId),
    /// Blocks (revokes) a device used in an incident (incident permission
    /// `block_devices`).
    BlockDevice(DeviceBlock),
    /// Asks for access for a helper without an account: a guest ID (or, with `guest`, a new
    /// code for one) and a code for all their devices (ADR-0077, ADR-0084); with
    /// `assign_role` in the incident.
    CreateGuest(GuestRequest),
    /// Sets when a guest's access ends, e.g. at the end of duty (ADR-0077); with
    /// `assign_role` in the guest's incident.
    SetGuestAccess(GuestAccess),
    /// Asks for the incidents the user takes part in (all with `manage_incidents`).
    ListIncidents,
    /// Asks for the people the server knows, to suggest them when granting a role.
    ListPeople,
    /// Asks for the state of an incident's map region (MAP-8, ADR-0062).
    GetMapRegion(IncidentId),
    /// Asks the server to cut a new area of an incident's map region (incident permission
    /// `manage_map`, ADR-0121).
    CutMapRegion(MapRegionCut),
    /// Asks the server to remove one area of an incident's map region (incident permission
    /// `manage_map`, ADR-0121).
    RemoveMapArea(MapAreaRemoval),
    /// Asks for a ticket to read an incident's map region.
    MapTicket(IncidentId),
    /// Searches an address for an incident's map (incident permission `manage_map` or
    /// `edit_units`; ADR-0066).
    Geocode(GeocodeRequest),
    /// Asks for the profile pictures of these people (ADR-0047).
    GetAvatars(Vec<UserId>),
    /// Sets (or, without image, removes) the user's own profile picture in ORDO.
    SetAvatar(AvatarImage),
    /// Sets (or, with `None`, clears) the user's own display name (ORG-7).
    SetName(Option<String>),
    /// Asks for the user's own profile: their language (ADR-0100).
    GetProfile,
    /// Sets (or, with `None`, clears) the user's own language, e.g. `"fr"` (I18N-1,
    /// ADR-0100).
    SetLanguage(Option<String>),
    /// Asks for the organisation roles (ORG-9; permission `manage_roles`).
    GetOrganisationRoles,
    /// Grants or withdraws an organisation role (permission `manage_roles`).
    SetOrganisationRole(OrganisationRoleChange),
    /// Asks for the local login accounts (ORG-10; permission `manage_accounts`).
    GetAccounts,
    /// Creates, resets or deletes a local login account (permission `manage_accounts`).
    ChangeAccount(AccountChange),
    /// Asks for the upstream login providers (ORG-11; permission `manage_accounts`).
    GetLoginProviders,
    /// Starts a test login through a new or changed provider (permission
    /// `manage_accounts`).
    TestLoginProvider(LoginProviderDraft),
    /// Saves the provider of a passed test login, named by its token (permission
    /// `manage_accounts`).
    SaveLoginProvider(String),
    /// Deletes a provider, named by its ID (permission `manage_accounts`).
    DeleteLoginProvider(String),
    /// Asks for a ticket to upload or download an attachment (ADR-0033).
    BlobTicket(BlobRequest),
    /// Asks for a ticket to fetch a patient's handover document (ADR-0089; permission to
    /// read `med.clinical`).
    DocumentTicket(DocumentRequest),
    /// Asks the server to answer `pong`: the line is alive.
    Ping,
}

/// Where to cut a map region (MAP-8): a centre and a radius. Degrees × 10⁷, as PMTiles
/// stores them, so the message stays exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapRegionRequest {
    /// Latitude of the centre, degrees × 10⁷.
    #[serde(rename = "latE7")]
    pub lat_e7: i32,
    /// Longitude of the centre, degrees × 10⁷.
    #[serde(rename = "lonE7")]
    pub lon_e7: i32,
    /// Radius in metres (1,000 to 50,000).
    pub radius_m: u32,
}

/// A guest's access without an end of duty: it lasts until the incident is closed
/// (ADR-0083). The largest value the server stores.
pub const UNTIL_CLOSED: u64 = i64::MAX as u64;

/// A request for a guest's access (ADR-0077).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestRequest {
    /// The incident the guest helps in.
    pub incident: IncidentId,
    /// A guest made before, for a new code; none for a new guest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<UserId>,
    /// When the guest's access ends (ms since the Unix epoch): their end of duty, or
    /// [`UNTIL_CLOSED`]. Their code works until then too, for all their devices (ADR-0083, ADR-0084).
    pub until: u64,
    /// The name the guest is shown by in the incident, like a login's name (ORG-7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Chosen by the device, returned in the answer (e.g. the helper it is for); at most 64
    /// characters. The server keeps it nowhere.
    pub tag: String,
}

/// When a guest's access ends (ADR-0077).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestAccess {
    /// The guest's incident.
    pub incident: IncidentId,
    /// The guest.
    pub guest: UserId,
    /// The new end (ms since the Unix epoch); now or earlier ends it at once.
    pub until: u64,
}

/// The answer to `createGuest` (ADR-0077): the guest and their code, or neither
/// if refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuestPass {
    /// As in the request.
    pub tag: String,
    /// The incident.
    pub incident: IncidentId,
    /// The guest's ID; none if refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<UserId>,
    /// The link that pairs a device with the code, `https://<server>/?guest=<code>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The link as a QR code (SVG).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qr: Option<String>,
    /// When the code stops working (ms since the Unix epoch).
    pub expires: u64,
}

/// The longest tag of a guest request.
pub const GUEST_TAG_MAX: usize = 64;

/// An address search for an incident's map (ADR-0066): free text, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeocodeRequest {
    /// The incident whose map the place is for (decides who may search).
    pub incident: IncidentId,
    /// What was typed, e.g. "Marktplatz 1, Augsburg" (1 to 200 characters).
    pub query: String,
}

/// The longest query the server passes on.
pub const GEOCODE_QUERY_MAX: usize = 200;

/// A place found by an address search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeocodedPlace {
    /// The place as the geocoder names it, e.g. "Marktplatz 1, 86150 Augsburg".
    pub label: String,
    /// Latitude, degrees × 10⁷ (as the map region request).
    #[serde(rename = "latE7")]
    pub lat_e7: i32,
    /// Longitude, degrees × 10⁷.
    #[serde(rename = "lonE7")]
    pub lon_e7: i32,
}

/// How an address search went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GeocodeStatus {
    /// Searched; the places (maybe none) are the answer.
    #[default]
    Found,
    /// This server has no address search.
    Off,
    /// Not allowed for this incident, or the query was empty or too long.
    Refused,
    /// The geocoder did not answer or answered with an error; try again later.
    Failed,
}

/// The answer to `geocode`: the places found for the query, best first (at most five).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Geocoded {
    /// The query as sent, so an answer is matched to its question.
    pub query: String,
    /// How it went.
    #[serde(default)]
    pub status: GeocodeStatus,
    /// The places, best first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<GeocodedPlace>,
}

/// A new area of an incident's map region: where to cut it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapRegionCut {
    /// The incident.
    pub incident: IncidentId,
    /// Centre and radius.
    pub area: MapRegionRequest,
    /// The place's name, from the address search.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// One area of an incident's map region to remove (ADR-0121).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapAreaRemoval {
    /// The incident.
    pub incident: IncidentId,
    /// The area's ID (a ULID).
    pub area: String,
}

/// An area of an incident's map region (ADR-0121).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapArea {
    /// The area's ID (a ULID).
    pub id: String,
    /// Centre and radius.
    pub area: MapRegionRequest,
    /// The place's name, if one was chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Size of the area's own tiles.
    pub bytes: u64,
    /// When it was cut, ms since the Unix epoch.
    pub at: u64,
}

/// The answer to `mapTicket`: a ticket for `GET /tiles/<incident ULID>.pmtiles` (header
/// `Authorization: Bearer <ticket>`), or none if the user may not read the incident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapTicket {
    /// The incident.
    pub incident: IncidentId,
    /// The ticket, valid for 12 hours; `None`: not allowed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
}

/// A request for a patient's handover document (ADR-0089).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentRequest {
    /// The incident.
    pub incident: IncidentId,
    /// The patient's triage tag number.
    pub tag: String,
    /// The device's offset from UTC in minutes, for the times in the document.
    pub utc_offset_minutes: i32,
}

/// The answer to `documentTicket`: a ticket for `GET /documents/handover` (header
/// `Authorization: Bearer <ticket>`), or none if the user may not read the clinical
/// compartment of the incident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentTicket {
    /// The incident.
    pub incident: IncidentId,
    /// The patient's triage tag number.
    pub tag: String,
    /// The ticket, for one fetch within two minutes; `None`: not allowed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
}

/// How far an incident's map region is (MAP-8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MapRegionState {
    /// No region (or the user may not see its state).
    #[default]
    None,
    /// Being cut.
    Running,
    /// Ready at `/tiles/<incident ULID>.pmtiles`.
    Ready,
    /// The last cut failed; an earlier region stays.
    Failed,
}

/// The map region, its areas and the cutting of a new one (answer to `getMapRegion`,
/// `cutMapRegion`, `removeMapArea`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapRegion {
    /// The incident the region belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incident: Option<IncidentId>,
    /// State.
    pub state: MapRegionState,
    /// Tiles fetched (running).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<u64>,
    /// Tiles to fetch (running).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    /// Size of the region file, the union of the areas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
    /// Centre and radius of the area being cut (running).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<MapRegionRequest>,
    /// When the region file was written, ms since the Unix epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<u64>,
    /// Why the last cut failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The areas the region is made of, newest first (ADR-0121).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub areas: Vec<MapArea>,
}

/// A request for an attachment ticket. Attachments are encrypted on the device and named
/// by the BLAKE3 hash of their ciphertext; each belongs to a stream (incident and
/// compartment), whose need-to-know rules decide (ADR-0033).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobRequest {
    /// The incident.
    pub incident: IncidentId,
    /// The compartment of the event that refers to the attachment.
    pub compartment: CompartmentId,
    /// BLAKE3 hash of the ciphertext.
    #[serde(with = "fixed_bytes")]
    pub hash: [u8; 32],
    /// Size in bytes (for uploads; ignored for downloads).
    pub size: u64,
    /// Upload (`true`) or download.
    pub upload: bool,
}

/// The answer to a [`BlobRequest`]: a ticket for `PUT`/`GET /blobs/<hash>` (header
/// `Authorization: Bearer <ticket>`), or none if not allowed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlobTicket {
    /// The attachment.
    #[serde(with = "fixed_bytes")]
    pub hash: [u8; 32],
    /// Upload or download.
    pub upload: bool,
    /// The ticket, valid for a few minutes; `None`: not allowed (or too large).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
}

/// An uploaded profile picture: JPEG, PNG or WebP, at most [`MAX_AVATAR_BYTES`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarImage {
    /// The image; `None` removes the picture uploaded in ORDO.
    #[serde(with = "serde_bytes", default, skip_serializing_if = "Option::is_none")]
    pub image: Option<Vec<u8>>,
}

/// Largest profile picture in bytes.
pub const MAX_AVATAR_BYTES: usize = 128 * 1024;

/// The profile picture of a person, resolved by the server: uploaded in ORDO, else from
/// the identity provider, else from Gravatar (ADR-0047).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Avatar {
    /// The person.
    pub user: UserId,
    /// The image, if there is one.
    #[serde(with = "serde_bytes", default, skip_serializing_if = "Option::is_none")]
    pub image: Option<Vec<u8>>,
    /// Their display name (ORG-7), if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

// [impl->dsn~ui-texts~3]
/// The user's own profile (ADR-0100): what follows them to every device. Never sent about
/// anyone else.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// The language they chose for ORDO's interface, e.g. `"fr"`; none: not chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// Whether `tag` is a language tag the server keeps: two or three lower-case letters,
/// optionally `-` and a region of two letters or three digits (e.g. `es-419`).
pub fn is_language_tag(tag: &str) -> bool {
    let (language, region) = match tag.split_once('-') {
        Some((l, r)) => (l, Some(r)),
        None => (tag, None),
    };
    (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_lowercase())
        && region.is_none_or(|r| {
            (r.len() == 2 && r.bytes().all(|b| b.is_ascii_uppercase()))
                || (r.len() == 3 && r.bytes().all(|b| b.is_ascii_digit()))
        })
}

/// Whether `bytes` is a JPEG, PNG or WebP image of acceptable size.
pub fn is_avatar_image(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_AVATAR_BYTES
        && (bytes.starts_with(&[0xff, 0xd8, 0xff])
            || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || (bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP"))
}

/// The app's views and functions a user may use in one incident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncidentPermissions {
    /// The incident.
    pub incident: IncidentId,
    /// Permission names, e.g. `view_situation`, `edit_units`.
    pub permissions: Vec<String>,
}

/// An incident as listed for a person (ADR-0046).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncidentSummary {
    /// The incident.
    pub incident: IncidentId,
    /// Its name.
    pub name: String,
    /// Planned, active or closed.
    pub state: crate::incidents::IncidentState,
    /// Whether the running incident is paused.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    /// Planned start, ms since the Unix epoch.
    #[serde(default, rename = "startsAt", skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<u64>,
    /// The person's roles in it.
    pub roles: Vec<String>,
    /// Whether the person may grant roles and change the state.
    pub manage: bool,
}

/// A local login account in the identity provider (ORG-10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    /// The login name.
    pub email: String,
    /// The person's name, shown in ORDO.
    pub name: String,
}

/// A change to a local login account. Passwords travel only in these messages; the server
/// hashes them and does not keep them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountChange {
    /// A new account with its first password.
    Create {
        /// Login name.
        email: String,
        /// The person's name.
        name: String,
        /// First password.
        password: String,
    },
    /// A new password for an account.
    SetPassword {
        /// Login name.
        email: String,
        /// New password.
        password: String,
    },
    /// Deletes an account and ends the person's logins.
    Delete {
        /// Login name.
        email: String,
    },
}

/// Why a change to an account was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountError {
    /// Not an e-mail address, or no name.
    Invalid,
    /// The password is shorter than 12 characters or longer than 72 bytes.
    PasswordLength,
    /// An account with this e-mail address exists.
    Exists,
    /// No such account.
    NotFound,
    /// The identity provider refused, e.g. for an account from its configuration.
    Refused,
    /// The identity provider is not reachable.
    Unreachable,
}

/// A new or changed OpenID Connect provider, to be tested (ORG-11, ADR-0063).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginProviderDraft {
    /// The provider being changed; none for a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The button text on the login page, e.g. "DRK-Konto".
    pub name: String,
    /// The provider's issuer URL.
    pub issuer: String,
    /// ORDO's client ID at the provider.
    pub client_id: String,
    /// The client secret; none when changing keeps the old one. Never sent back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
    /// Accept e-mail addresses the provider does not mark as verified (Entra ID).
    #[serde(default)]
    pub skip_email_verified: bool,
}

/// An upstream login provider as the identity provider keeps it (without its secret).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginProvider {
    /// ID, e.g. `drk-konto`.
    pub id: String,
    /// The button text.
    pub name: String,
    /// Kind, e.g. `oidc`, `ldap`.
    pub kind: String,
    /// OpenID Connect: the issuer URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    /// OpenID Connect: ORDO's client ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// OpenID Connect: unverified e-mail addresses are accepted.
    #[serde(default)]
    pub skip_email_verified: bool,
    /// Whether ORDO may change it (OpenID Connect providers not from the configuration).
    pub editable: bool,
}

/// How a test login went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoginTestState {
    /// Waiting for the login in the browser.
    Waiting,
    /// Logged in: the identity ORDO would take.
    Passed {
        /// The ORDO user ID.
        user: String,
        /// The name from the provider.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        /// The e-mail address from the provider.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        email: Option<String>,
    },
    /// The login failed.
    Failed(String),
}

/// A running test login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginTest {
    /// Names the test when saving.
    pub token: String,
    /// The page that starts the test login, to open in a new browser tab.
    pub url: String,
    /// The provider's name.
    pub name: String,
    /// How it went so far.
    pub state: LoginTestState,
}

/// Why a change to a login provider was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoginProviderError {
    /// Name, issuer URL, client ID or secret missing or invalid.
    Invalid,
    /// No such provider, or it cannot be changed.
    NotFound,
    /// The test expired, failed or has not passed yet.
    NotTested,
    /// The identity provider refused (e.g. connectors cannot be changed through its API).
    Refused,
    /// The identity provider is not reachable.
    Unreachable,
}

/// The upstream login providers (answer to `getLoginProviders`, `testLoginProvider`,
/// `saveLoginProvider` and `deleteLoginProvider`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginProviders {
    /// Whether this server manages login providers (and the user may).
    pub managed: bool,
    /// The redirect URI to register at a provider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_uri: Option<String>,
    /// The providers, sorted by ID.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<LoginProvider>,
    /// The user's running test login, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test: Option<LoginTest>,
    /// Why the last change was not made, if it was not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<LoginProviderError>,
}

/// The local login accounts (answer to `getAccounts` and `changeAccount`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Accounts {
    /// Whether this server manages local accounts (and the user may): false without
    /// permission `manage_accounts` or without a connection to the identity provider's API.
    pub managed: bool,
    /// The accounts, sorted by e-mail address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<Account>,
    /// Why the last change was not made, if it was not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<AccountError>,
}

/// Shortest password for a local account, in characters (ORG-10).
pub const MIN_PASSWORD_CHARS: usize = 12;
/// Longest password for a local account, in bytes (bcrypt's limit).
pub const MAX_PASSWORD_BYTES: usize = 72;

/// Whether `password` fits the limits for local accounts.
pub fn password_fits(password: &str) -> bool {
    password.chars().count() >= MIN_PASSWORD_CHARS && password.len() <= MAX_PASSWORD_BYTES
}

/// The organisation roles administrators grant in ORDO (ORG-9).
pub const ORGANISATION_ROLES: [&str; 2] = ["admin", "planner"];

/// An organisation role of a person (ORG-9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganisationRole {
    /// The person.
    pub user: UserId,
    /// The role, e.g. `planner`.
    pub role: String,
    /// Until when it counts (ms since the Unix epoch); none: no end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<u64>,
    /// From the server's configuration: shown, not changed in ORDO.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed: bool,
}

/// Grants (`grant`, optionally until `valid_until`) or withdraws an organisation role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganisationRoleChange {
    /// The person.
    pub user: UserId,
    /// One of [`ORGANISATION_ROLES`].
    pub role: String,
    /// Grant (true) or withdraw (false).
    pub grant: bool,
    /// Until when the grant counts (ms since the Unix epoch); none: no end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<u64>,
}

/// A paired device, as listed for its person or an admin (SEC-4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// The device.
    pub device: DeviceId,
    /// Its person.
    pub user: UserId,
    /// When it was paired (ms), if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired: Option<u64>,
    /// End of its login (ms), if limited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<u64>,
    /// Its name, as chosen at pairing (ORG-8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether it has an open connection now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub connected: bool,
}

/// The devices used in an incident: those of everyone with a role there (ORG-12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncidentDevices {
    /// The incident.
    pub incident: IncidentId,
    /// Its devices; empty without the incident permission `block_devices`.
    pub devices: Vec<DeviceInfo>,
}

/// A device to block in an incident.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceBlock {
    /// The incident whose permission allows it.
    pub incident: IncidentId,
    /// The device.
    pub device: DeviceId,
}

/// Identifies the device, proves its key and asks for streams.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// The user working on the device.
    pub user: UserId,
    /// The device.
    pub device: DeviceId,
    /// Streams the device wants, with the last sequence number it already has.
    pub subscriptions: Vec<Subscription>,
    /// The device's public X-Wing key (ADR-0080): the server seals the
    /// data keys for it. Covered by `proof`.
    #[serde(with = "serde_bytes", default)]
    pub kem_key: Vec<u8>,
    /// Ed25519 signature of the server's challenge and the KEM key with the device key
    /// (`ordo_crypto::hello_message`).
    #[serde(with = "fixed_bytes")]
    pub proof: [u8; 64],
    /// The protocol version the device speaks on this connection; none is `1.0`
    /// (ADR-0052).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<crate::version::Version>,
}

/// A random challenge the server sends right after the connection opens; the device
/// answers with a [`Hello`] that signs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Challenge {
    /// 32 random bytes, used once.
    #[serde(with = "fixed_bytes")]
    pub nonce: [u8; 32],
    /// The protocol versions the server supports (ADR-0052).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions: Option<crate::version::VersionRange>,
}

/// A stream the device wants, and how far it already is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subscription {
    /// Incident.
    pub incident: IncidentId,
    /// Compartment.
    pub compartment: CompartmentId,
    /// Last sequence number the device has (0 if none).
    pub after: u64,
}

/// From the server to a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServerMessage {
    /// First message on every connection.
    Challenge(Challenge),
    /// Answer to [`Hello`].
    Welcome(Welcome),
    /// The server refused the connection.
    Refused(Rejection),
    /// Newly ordered events of one stream.
    Deliver(Delivery),
    /// An event from the device was not accepted.
    Rejected(Rejected),
    /// The paired devices the user may see (answer to `listDevices` and `revokeDevice`).
    Devices(Vec<DeviceInfo>),
    /// The devices used in an incident (answer to `listIncidentDevices` and `blockDevice`,
    /// ).
    IncidentDevices(IncidentDevices),
    /// The incidents the user may open (answer to `listIncidents`).
    Incidents(Vec<IncidentSummary>),
    /// The people the server knows (answer to `listPeople`): empty for those who may not
    /// grant roles anywhere.
    People(Vec<UserId>),
    /// An incident's map region (answer to `getMapRegion`, `cutMapRegion` and
    /// `removeMapArea`).
    MapRegion(MapRegion),
    /// Answer to `mapTicket`.
    MapTicket(MapTicket),
    /// Answer to `geocode` (ADR-0066).
    Geocoded(Geocoded),
    /// Answer to `createGuest` (ADR-0077).
    Guest(GuestPass),
    /// Profile pictures (answer to `getAvatars` and `setAvatar`).
    Avatars(Vec<Avatar>),
    /// The user's own profile (answer to `getProfile` and `setLanguage`, also sent to their
    /// other connections when it changes; ).
    Profile(Profile),
    /// The organisation roles (answer to `getOrganisationRoles` and `setOrganisationRole`,
    /// ): empty without permission `manage_roles`.
    OrganisationRoles(Vec<OrganisationRole>),
    /// The local login accounts (answer to `getAccounts` and `changeAccount`, 1.2).
    Accounts(Accounts),
    /// The upstream login providers (answer to the login provider messages, 1.2).
    LoginProviders(LoginProviders),
    /// Answer to `blobTicket`.
    BlobTicket(BlobTicket),
    /// Answer to `documentTicket`.
    DocumentTicket(DocumentTicket),
    /// Answer to `ping`.
    Pong,
}

/// Which streams the device gets, and the keys it needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// Streams the device will receive.
    pub granted: Vec<Subscription>,
    /// Streams the user may not read. The device receives nothing of them.
    pub denied: Vec<StreamRef>,
    /// Compartments whose payloads must be sealed.
    pub protected: Vec<CompartmentId>,
    /// Data keys for protected compartments the user may read.
    pub keys: Vec<KeyGrant>,
    /// What the user may do beyond reading and writing compartments, e.g.
    /// `manage_devices`; the app shows or hides functions accordingly (ADR-0035).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    /// Per subscribed incident: the app's views and functions the user's roles allow there
    /// (e.g. `view_situation`, `edit_units`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub incident_permissions: Vec<IncidentPermissions>,
    /// Until when (ms since the Unix epoch) the login of this device is valid; the device
    /// locks itself afterwards, also offline, until the person logs in again (ADR-0040).
    /// `None`: no limit (devices paired by hand for development).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub valid_until: Option<u64>,
    /// The protocol version agreed for this connection (ADR-0052).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<crate::version::Version>,
}

/// An incident compartment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamRef {
    /// Incident.
    pub incident: IncidentId,
    /// Compartment.
    pub compartment: CompartmentId,
}

// [impl->dsn~sealed-key-grants~1]
/// A compartment data key for one device, sealed for the device's X-Wing key from its
/// hello (ADR-0080): only that device opens it, not a proxy that ends TLS.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyGrant {
    /// Incident.
    pub incident: IncidentId,
    /// Compartment.
    pub compartment: CompartmentId,
    /// Name of the key.
    pub key_id: KeyId,
    /// The X-Wing encapsulation for the device.
    #[serde(with = "serde_bytes")]
    pub encapsulated: Vec<u8>,
    /// The key, encrypted (`ordo_crypto::kem`), bound to the device and the three fields
    /// above.
    #[serde(with = "serde_bytes")]
    pub ciphertext: Vec<u8>,
}

/// A compartment data key as the device stores it, protected by its storage key
/// (ADR-0041).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredKey {
    /// Incident.
    pub incident: IncidentId,
    /// Compartment.
    pub compartment: CompartmentId,
    /// Name of the key.
    pub key_id: KeyId,
    /// The key.
    #[serde(with = "fixed_bytes")]
    pub key: [u8; 32],
}

impl core::fmt::Debug for StoredKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("StoredKey")
            .field("incident", &self.incident)
            .field("compartment", &self.compartment)
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

impl core::fmt::Debug for KeyGrant {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("KeyGrant")
            .field("incident", &self.incident)
            .field("compartment", &self.compartment)
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

/// Newly ordered events of one stream, in sequence order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Delivery {
    /// Incident.
    pub incident: IncidentId,
    /// Compartment.
    pub compartment: CompartmentId,
    /// The events.
    pub events: Vec<SequencedEvent>,
}

/// An event that was not accepted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rejected {
    /// The event.
    pub event: EventId,
    /// Why.
    pub reason: Rejection,
}

/// Why the server did not accept something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Rejection {
    /// The event body could not be decoded.
    Malformed,
    /// The device is not registered for this user.
    UnknownDevice,
    /// The hello did not prove the device key (missing challenge or wrong proof).
    NotAuthenticated,
    /// The login of this device has expired or was ended; the person must log in again.
    LoginExpired,
    /// The device was revoked (lost, stolen, retired); it deletes its local data.
    Revoked,
    /// Author in the event doesn't match the connected user and device.
    WrongAuthor,
    /// The signature is not valid.
    BadSignature,
    /// The user may not write to this compartment.
    Forbidden,
    /// The compartment is protected and the payload is not sealed with its current key,
    /// or it is unprotected and the payload is sealed.
    WrongSealing,
    /// The event's clock is too far ahead of the server's.
    ClockAhead,
    /// The client sent a push before hello.
    NotConnected,
    /// An event with this ID but different content was already ordered.
    DuplicateId,
    /// The person's roles changed: the device reconnects to get what it may read now
    /// (ADR-0046). Not an error.
    RolesChanged,
    /// The hello named a protocol version outside the range the server supports
    /// (ADR-0052); the challenge named the range.
    UnsupportedVersion,
}

/// Encodes a message as CBOR.
pub fn encode<T: Serialize>(message: &T) -> Result<Vec<u8>, CodecError> {
    codec::to_cbor(message)
}

/// Decodes a message from CBOR.
pub fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, CodecError> {
    codec::from_cbor(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ordo_core::Ulid;

    // [utest->dsn~device-revocation~1]
    #[test]
    fn avatar_images_are_checked() {
        assert!(is_avatar_image(&[0xff, 0xd8, 0xff, 0xe0]));
        assert!(is_avatar_image(b"\x89PNG\r\n\x1a\nrest"));
        assert!(is_avatar_image(b"RIFF\0\0\0\0WEBPVP8 "));
        assert!(!is_avatar_image(b"<svg xmlns=..."), "no SVG (scripts)");
        assert!(!is_avatar_image(&vec![0xff; MAX_AVATAR_BYTES + 1]));
        let set = ClientMessage::SetAvatar(AvatarImage {
            image: Some(vec![0xff, 0xd8, 0xff]),
        });
        assert_eq!(
            decode::<ClientMessage>(&encode(&set).unwrap()).unwrap(),
            set
        );
    }

    // [utest->dsn~ui-texts~3]
    #[test]
    fn profile_messages_round_trip_and_only_language_tags_are_kept() {
        for message in [
            ClientMessage::GetProfile,
            ClientMessage::SetLanguage(Some("fr".into())),
            ClientMessage::SetLanguage(None),
        ] {
            assert_eq!(
                decode::<ClientMessage>(&encode(&message).unwrap()).unwrap(),
                message
            );
        }
        let mut expected = vec![0x6a];
        expected.extend_from_slice(b"getProfile");
        assert_eq!(encode(&ClientMessage::GetProfile).unwrap(), expected);
        let profile = ServerMessage::Profile(Profile {
            language: Some("es".into()),
        });
        assert_eq!(
            decode::<ServerMessage>(&encode(&profile).unwrap()).unwrap(),
            profile
        );
        assert!(
            !encode(&Profile::default())
                .unwrap()
                .windows(8)
                .any(|w| w == b"language"),
            "no language: none sent"
        );
        for tag in ["de", "fr", "es-419", "pt-BR", "ast"] {
            assert!(is_language_tag(tag), "{tag}");
        }
        for tag in ["", "d", "DE", "deutsch", "de-", "de-de", "de-1234", "<b>"] {
            assert!(!is_language_tag(tag), "{tag}");
        }
    }

    // [utest->dsn~address-search~1]
    #[test]
    fn address_search_messages_round_trip() {
        let incident = IncidentId::new(
            Ulid::from_parts(5, 6).unwrap(),
            &"ordo.example.org".parse().unwrap(),
        );
        let ask = ClientMessage::Geocode(GeocodeRequest {
            incident,
            query: "Rathausplatz Augsburg".into(),
        });
        assert_eq!(
            decode::<ClientMessage>(&encode(&ask).unwrap()).unwrap(),
            ask
        );
        let found = ServerMessage::Geocoded(Geocoded {
            query: "Rathausplatz Augsburg".into(),
            status: GeocodeStatus::Found,
            places: vec![GeocodedPlace {
                label: "Rathausplatz, 86150 Augsburg".into(),
                lat_e7: 483_689_000,
                lon_e7: 108_978_000,
            }],
        });
        assert_eq!(
            decode::<ServerMessage>(&encode(&found).unwrap()).unwrap(),
            found
        );
        // Fields as the schema names them: "latE7", "lonE7", status in camelCase.
        let off = Geocoded {
            query: "x".into(),
            status: GeocodeStatus::Off,
            places: Vec::new(),
        };
        let bytes = encode(&off).unwrap();
        assert!(bytes.windows(3).any(|w| w == b"off"));
        assert!(
            !bytes.windows(6).any(|w| w == b"places"),
            "no empty list sent"
        );
    }

    #[test]
    fn device_messages_match_the_schema() {
        // A unit variant is a plain text string in CBOR: "listDevices" (11 bytes).
        let mut expected = vec![0x6b];
        expected.extend_from_slice(b"listDevices");
        assert_eq!(encode(&ClientMessage::ListDevices).unwrap(), expected);

        let device = DeviceId(Ulid::from_parts(1, 2).unwrap());
        let revoke = ClientMessage::RevokeDevice(device);
        assert_eq!(
            decode::<ClientMessage>(&encode(&revoke).unwrap()).unwrap(),
            revoke
        );
        let list = ServerMessage::Devices(vec![DeviceInfo {
            device,
            user: "anna@ordo.example.org".parse().unwrap(),
            paired: Some(1),
            valid_until: None,
            name: Some("Firefox auf Android".into()),
            connected: true,
        }]);
        assert_eq!(
            decode::<ServerMessage>(&encode(&list).unwrap()).unwrap(),
            list
        );
        let revoked = ServerMessage::Refused(Rejection::Revoked);
        assert_eq!(
            decode::<ServerMessage>(&encode(&revoked).unwrap()).unwrap(),
            revoked
        );
        let incident = IncidentId::new(
            Ulid::from_parts(3, 4).unwrap(),
            &"ordo.example.org".parse().unwrap(),
        );
        for message in [
            ClientMessage::ListIncidentDevices(incident.clone()),
            ClientMessage::BlockDevice(DeviceBlock {
                incident: incident.clone(),
                device,
            }),
        ] {
            assert_eq!(
                decode::<ClientMessage>(&encode(&message).unwrap()).unwrap(),
                message
            );
        }
        let answer = ServerMessage::IncidentDevices(IncidentDevices {
            incident,
            devices: Vec::new(),
        });
        assert_eq!(
            decode::<ServerMessage>(&encode(&answer).unwrap()).unwrap(),
            answer
        );
    }
}
