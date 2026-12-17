# Architecture Decision Records

Decisions in [MADR 4](https://adr.github.io/madr/) format, one file per decision.
A decision is never edited to mean something else: it is superseded by a new ADR.

| ADR | Decision | Status | Date |
|---|---|---|---|
| [0001](0001-local-first-event-sourcing.md) | Store data as events, local-first | proposed | 2026-11-07 |
| [0002](0002-rust-everywhere.md) | Use Rust for server and client | accepted | 2026-11-07 |
| [0003](0003-leptos-pwa.md) | Leptos as UI framework; PWA first | proposed | 2026-11-07 |
| [0004](0004-sqlite-default-postgresql-optional.md) | SQLite by default, PostgreSQL optional | proposed | 2026-11-07 |
| [0005](0005-own-sync-protocol.md) | Own sync protocol on WebSocket with CBOR | proposed | 2026-11-07 |
| [0006](0006-maplibre-pmtiles.md) | MapLibre GL JS and PMTiles for offline maps | accepted | 2026-11-10 |
| [0007](0007-licence-agpl.md) | Licence the software under AGPL-3.0-or-later | accepted | 2026-11-08 |
| [0008](0008-german-profile-first.md) | German (DE) regional profile first | accepted | 2026-11-07 |
| [0009](0009-layered-data-profiles.md) | Regional profiles as layered data packages | proposed | 2026-11-08 |
| [0010](0010-layered-modular-platform.md) | Platform, shared modules and service packages | accepted | 2026-11-08 |
| [0011](0011-workspaces-as-data.md) | Role-based workspaces defined as data | accepted | 2026-11-08 |
| [0012](0012-data-compartments.md) | Data compartments | proposed | 2026-11-08 |
| [0013](0013-connectors-as-events.md) | Connectors as versioned published events | proposed | 2026-11-08 |
| [0014](0014-clinical-trust-model.md) | Trust model for clinical data | proposed | 2026-11-08 |
| [0015](0015-cloud-ready-monolith.md) | Cloud-ready modular monolith | proposed | 2026-11-08 |
| [0016](0016-own-federation-protocol.md) | Own incident-scoped federation, inspired by Matrix | proposed | 2026-11-08 |
| [0017](0017-qualified-ids-signed-events.md) | Server-qualified IDs and signed events from day one | proposed | 2026-11-08 |
| [0018](0018-open-specifications.md) | Spec-first open specifications under permissive licences | accepted | 2026-11-08 |
| [0019](0019-med-package-first.md) | Med package first in the MVP | accepted | 2026-11-08 |
| [0020](0020-accessibility-target.md) | Accessibility target EN 301 549 / WCAG 2.2 AA | accepted | 2026-11-08 |
| [0021](0021-design-system.md) | Design system on W3C design tokens | proposed | 2026-11-08 |
| [0022](0022-open-standards-first.md) | Open standards first | accepted | 2026-11-08 |
| [0023](0023-docs-as-code.md) | Docs-as-code with arc42, MADR and OpenFastTrace | accepted | 2026-11-08 |
| [0024](0024-server-derived-connectors.md) | Connector events are derived by the server that orders the source compartment | proposed | 2026-11-08 |
| [0025](0025-workspace-navigation.md) | Navigation: workspace launcher plus view rail or bottom bar | accepted, amended by 0026 | 2026-11-08 |
| [0026](0026-navigation-at-the-bottom-on-phones.md) | Navigation at the bottom on phones, menu included | accepted | 2026-11-08 |
| [0027](0027-epcr-forms-from-the-profile.md) | Patient care record: forms from the profile, values as events | accepted, amended by 0037 | 2026-11-08 |
| [0028](0028-patient-photos-in-sealed-events.md) | Patient photos as small images inside sealed events | superseded by 0033 | 2026-11-08 |
| [0029](0029-edit-records-in-place.md) | Edit records in place, not in modal dialogs | accepted | 2026-11-08 |
| [0030](0030-command-palette.md) | Command palette and keyboard shortcuts | accepted, amended by 0036 | 2026-11-08 |
| [0031](0031-command-structure-from-doctrine.md) | Command structure as data, following the official doctrine | accepted | 2026-11-08 |
| [0032](0032-reuse-open-source-first.md) | Use existing open-source building blocks before building our own | accepted | 2026-11-08 |
| [0033](0033-attachments-in-an-object-store.md) | Attachments: encrypted, content-addressed blobs in an object store | accepted | 2026-11-09 |
| [0034](0034-device-storage-sqlite-opfs.md) | Device storage: SQLite on the browser's file system, in a worker | accepted | 2026-11-09 |
| [0035](0035-authorization-with-cedar.md) | Roles and permissions as Cedar policies | accepted | 2026-11-08 |
| [0036](0036-language-independent-shortcuts.md) | Shortcuts and command names are the same in every language | accepted | 2026-11-08 |
| [0037](0037-epcr-forms-as-fhir-questionnaire.md) | ePCR forms as an HL7 FHIR Questionnaire | accepted | 2026-11-08 |
| [0038](0038-login-and-device-pairing.md) | Login: OpenID Connect, device keys and QR pairing | accepted, amended by 0039 | 2026-11-08 |
| [0039](0039-dex-in-every-installation.md) | Dex in every installation; ORDO speaks only OpenID Connect | accepted | 2026-11-08 |
| [0040](0040-access-ends-only-on-positive-evidence.md) | Device logins expire after a timeout; unreachability alone ends nothing early | accepted | 2026-11-08 |
| [0041](0041-encryption-at-rest-on-devices.md) | Encryption at rest on devices: envelope encryption with a device-bound key | accepted | 2026-11-08 |
| [0042](0042-post-quantum-readiness.md) | Post-quantum readiness: hybrid key exchange now, replaceable algorithms throughout | accepted | 2026-11-10 |
| [0043](0043-supply-chain.md) | Supply chain: bills of materials on every build, signed releases with provenance | accepted | 2026-11-10 |
| [0044](0044-federation-across-profiles.md) | Federation across profiles: shared meanings, local labels | accepted | 2026-11-08 |
| [0045](0045-triage-algorithms-as-reference.md) | Triage algorithms are shown as reference, never computed | accepted | 2026-11-09 |
| [0046](0046-roles-granted-per-incident.md) | Roles are granted per incident in ORDO, not taken from identity provider groups | accepted | 2026-11-09 |
| [0047](0047-profile-pictures.md) | Profile pictures: ORDO, then the identity provider, then Gravatar | accepted | 2026-11-09 |
| [0048](0048-openspec-not-adopted.md) | OpenSpec is not adopted; requirements stay in OpenFastTrace | accepted | 2026-11-10 |
| [0049](0049-header-layout-and-handedness.md) | Header layout, profile menu and handedness | accepted | 2026-11-10 |
| [0050](0050-hospital-capacity-sources.md) | Hospital capacity: entered by hand now, interfaces (IVENA, EDXL-HAVE) later | proposed | 2026-11-10 |
| [0051](0051-vim-movement-keys.md) | Vim movement keys in lists and the command palette | accepted | 2026-11-10 |
| [0052](0052-api-versions.md) | API versions: `major.minor` per specification, negotiated per connection and request | accepted | 2026-11-10 |
| [0053](0053-verbal-orders.md) | Orders given by voice or radio are recorded by the crew and confirmed later | accepted | 2026-11-13 |
| [0054](0054-tactical-symbols-generated.md) | Tactical symbols: generated at build time with `@taktische-zeichen/core`, kept in the profile | accepted | 2026-11-10 |
| [0055](0055-licence-notices.md) | Licence notices: `cargo-about` for the crates, a list for the other parts | accepted | 2026-11-10 |
| [0056](0056-uhs-staff-write-guard.md) | A UHS's patients are written by its staff, checked by the server per event | accepted; partly superseded by 0082 | 2026-11-11 |
| [0057](0057-map-region-cut-on-the-server.md) | Map regions are cut on the server from the open world map | accepted | 2026-11-11 |
| [0058](0058-drawing-at-the-map-centre.md) | Drawing on the map: corners set at the map's centre, no drawing library yet | superseded by 0064 | 2026-11-11 |
| [0059](0059-fuzzing-with-cargo-fuzz-and-clusterfuzzlite.md) | Fuzzing with cargo-fuzz, run continuously by ClusterFuzzLite | accepted | 2026-11-11 |
| [0060](0060-local-accounts-managed-in-ordo.md) | Local accounts are managed in ORDO, through Dex's API | accepted | 2026-11-11 |
| [0061](0061-workspaces-by-phase-and-administration-apart.md) | Workspaces by phase; administration apart from the incident | accepted; partly superseded by 0067 and 0070 | 2026-11-11 |
| [0062](0062-map-region-per-incident.md) | A map region per incident | accepted; amended by ADR-0121 | 2026-11-11 |
| [0063](0063-upstream-login-configured-in-ordo.md) | Upstream logins are configured in ORDO, through Dex's connector API, after a test login | accepted | 2026-11-12 |
| [0064](0064-map-editor-with-terra-draw.md) | The map is edited on its own page, with a toolbar, taps and Terra Draw | accepted; Page part superseded by 0065 | 2026-11-12 |
| [0065](0065-map-editing-in-preparation.md) | The map is edited in *Vorbereitung*, and kept offline by default | accepted; Page part superseded by 0067, placing a UHS by 0122 | 2026-11-13 |
| [0066](0066-address-search-with-nominatim.md) | Addresses are searched with Nominatim, through the ORDO server | accepted | 2026-11-13 |
| [0067](0067-command-overview-tiles-and-map-preparation.md) | The command's overview is a grid of tiles, and *Vorbereitung* has its own *Lagekarte* | accepted; *Vorbereitung* row superseded by 0095 | 2026-11-13 |
| [0068](0068-unit-master-data-on-the-server.md) | The organisation's vehicles are master data on the server | superseded by 0070 | 2026-11-13 |
| [0069](0069-uhs-counts-as-a-unit.md) | A UHS counts as a unit on scene, without a second record | accepted | 2026-11-13 |
| [0070](0070-units-planned-in-preparation-led-in-command.md) | Units are incident data, planned in *Vorbereitung* and led in *Führung* | accepted; partly superseded by 0074 | 2026-11-13 |
| [0071](0071-helper-register-in-its-own-compartment.md) | The helper register is a compartment of its own, deleted after the incident | accepted | 2026-11-13 |
| [0072](0072-registration-cards-read-with-rqrr.md) | Registration cards are read from a photo with rqrr; their format is profile data | accepted; partly superseded by 0073 | 2026-11-13 |
| [0073](0073-registration-cards-read-in-attempts-diet-kept.md) | Registration cards are read in several attempts, and their diet is kept | accepted | 2026-11-13 |
| [0074](0074-no-vehicles-file.md) | No file of the installation's vehicles | accepted | 2026-11-14 |
| [0075](0075-reports-recorded-in-dispatch.md) | Reports are recorded in *Disposition*, assigned as tasks, and become patients through the crew | accepted; superseded by 0081 | 2026-11-14 |
| [0076](0076-people-and-roles-in-one-list.md) | The incident's people and their roles in one list and one form | accepted | 2026-11-14 |
| [0077](0077-guest-access-by-one-time-qr-code.md) | Helpers without an account get access by a one-time QR code, until their duty ends | accepted; partly superseded by 0078 and 0083 | 2026-11-14 |
| [0078](0078-guest-codes-last-30-minutes-set-per-installation.md) | A guest's one-time code lasts 30 minutes, set per installation | accepted; superseded by 0083 | 2026-11-14 |
| [0079](0079-crew-workspace.md) | Crews get a workspace of their own: status, tasks, patient cases and transports | accepted | 2026-11-14 |
| [0080](0080-key-grants-sealed-per-device-with-x-wing.md) | Key grants are sealed for each device with X-Wing (X25519 and ML-KEM-768) | accepted | 2026-11-17 |
| [0081](0081-one-einsatzauftrag.md) | Reports and tasks become one *Einsatzauftrag* | accepted; partly superseded by 0085 | 2026-11-18 |
| [0082](0082-only-a-uhss-staff-writes-it.md) | Only a UHS's staff writes it; an empty list leaves it to its creator | accepted; partly superseded by 0086 and 0087 | 2026-11-18 |
| [0083](0083-guest-codes-last-as-long-as-the-access.md) | A guest's code works as long as the access it gives | accepted; partly superseded by 0084 | 2026-11-18 |
| [0084](0084-one-guest-code-pairs-all-their-devices.md) | One guest code pairs all of the guest's devices | accepted | 2026-11-19 |
| [0085](0085-several-units-on-one-einsatzauftrag.md) | Several units on one Einsatzauftrag, each with its own state | accepted | 2026-11-19 |
| [0086](0086-the-incident-command-sets-up-the-uhs.md) | The incident command sets up and manages every UHS | accepted; partly superseded by 0087 | 2026-11-19 |
| [0087](0087-patients-travel-between-units.md) | A patient is registered where they are found and handed over between units | accepted | 2026-11-20 |
| [0088](0088-record-overview-from-the-profile.md) | The record overview comes from the profile | accepted | 2026-11-20 |
| [0089](0089-handover-document-from-typst-templates.md) | The handover document is made from a Typst template in the profile | accepted | 2026-11-21 |
| [0090](0090-vim-keys-for-the-whole-app.md) | Vim keys for the whole app, turned on per device | accepted; partly superseded by 0091 | 2026-11-21 |
| [0091](0091-vim-keys-move-across-the-whole-page.md) | Vim keys move across the whole page | accepted | 2026-11-21 |
| [0092](0092-a-card-registered-twice-is-renumbered-by-the-later-registration.md) | A card registered twice is renumbered by the later registration | accepted | 2026-11-21 |
| [0093](0093-patients-apart-from-the-uhs.md) | Patients apart from the UHS: the record opens where the person works | accepted | 2026-11-21 |
| [0094](0094-component-gallery-in-the-app.md) | The component gallery is a page of the app | accepted | 2026-11-21 |
| [0095](0095-command-and-space-on-one-page.md) | Führung & Raum: the command structure and the situation map on one page | accepted; narrow layout superseded by 0097, placing a position by 0117 | 2026-11-22 |
| [0096](0096-ui-texts-in-fluent-files.md) | The app's texts are Fluent files per package, read with Project Fluent's own crates | accepted | 2026-11-22 |
| [0097](0097-command-and-space-in-tabs-when-narrow.md) | Führung & Raum in tabs where the page is narrow | accepted | 2026-11-22 |
| [0098](0098-transports-follow-the-unit-status.md) | Transports follow the unit's status, and the destination may come later | accepted | 2026-11-22 |
| [0099](0099-units-and-treatment-places-in-lage.md) | Units and treatment places in *Führung – Lage* | accepted | 2026-11-27 |
| [0100](0100-profile-page-and-language-per-person.md) | A profile page, and the language per person | accepted | 2026-11-27 |
| [0101](0101-access-by-role-and-assignment.md) | Access by role and assignment | accepted | 2026-11-27 |
| [0102](0102-building-blocks-screen-space-and-calm-pages.md) | Building blocks, screen space and calm pages | accepted | 2026-11-27 |
| [0103](0103-one-name-per-view-and-navigation-rules.md) | One name per view, and rules for the navigation | accepted | 2026-11-28 |
| [0104](0104-the-auftrag-card.md) | The Auftrag card | accepted | 2026-11-28 |
| [0105](0105-uhs-among-the-einsatzmittel.md) | The UHS among the Einsatzmittel, in one list | accepted | 2026-11-28 |
| [0106](0106-command-structure-from-left-to-right.md) | The command structure from left to right | accepted | 2026-11-28 |
| [0107](0107-notification-centre.md) | The bell as the notification centre | accepted | 2026-11-28 |
| [0108](0108-accent-per-package-in-the-frame.md) | An accent per package, in the frame only | accepted; the colour of Einsatzleitung superseded by 0120 | 2026-11-28 |
| [0109](0109-placing-a-position-under-another.md) | Placing a position under another | accepted | 2026-11-29 |
| [0110](0110-tactical-signs-in-the-command-structure.md) | Tactical signs in the command structure, in one colour | accepted | 2026-11-29 |
| [0111](0111-the-patient-record-as-a-file.md) | The patient record as a file | accepted | 2026-11-29 |
| [0112](0112-one-control-for-one-of-a-few.md) | One control for choosing one of a few | accepted | 2026-11-29 |
| [0113](0113-one-main-menu.md) | One main menu on every device | accepted | 2026-11-29 |
| [0114](0114-dates-and-times-never-ambiguous.md) | Dates and times that are never ambiguous | accepted | 2026-11-30 |
| [0115](0115-calmer-position-cards.md) | Calmer position cards in the command structure | accepted | 2026-11-30 |
| [0116](0116-the-thumb-side-on-phones.md) | The thumb side on phones | accepted | 2026-11-30 |
| [0117](0117-place-a-position-in-a-dialog.md) | Place a position in a dialog | accepted | 2026-11-30 |
| [0118](0118-put-off-a-condition-for-later.md) | Put off a condition for later | accepted | 2026-11-30 |
| [0119](0119-a-clean-start-for-the-first-pre-alpha.md) | A clean start for the first pre-alpha | accepted | 2026-12-01 |
| [0120](0120-plum-accent-for-the-command.md) | Plum as the accent of Einsatzleitung | accepted | 2026-12-01 |
| [0121](0121-a-map-base-of-several-areas.md) | A map base of several areas | accepted | 2026-12-01 |
| [0122](0122-place-a-uhs-in-its-dialog.md) | Place a UHS in its dialog | accepted | 2026-12-01 |
| [0123](0123-register-a-patient-from-where-you-are.md) | Register a patient from where you are | accepted | 2026-12-02 |
| [0124](0124-record-forms-translated-in-the-profile.md) | Record forms translated in the profile | accepted | 2026-12-17 |

To add a decision, copy the newest ADR, take the next number and set `status: proposed`.
