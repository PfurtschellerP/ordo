# Changelog

All notable changes to ORDO. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/). Before 1.0.0, any release may change formats
and interfaces; the release notes say how to move data across.

## [0.1.0-rc.1] – 2026-12-01

Release candidate of 0.1.0, to test the release itself: the signed multi-architecture
image, its provenance and bills of materials, and the GitHub release. It holds what 0.1.0
lists in its section of [the changelog](https://github.com/PfurtschellerP/ordo/blob/main/CHANGELOG.md).

## [0.1.0] – unreleased

The first pre-alpha. It is for trying ORDO at exercises and in tests, not for real
incidents: there is no medical-device assessment and no data protection review yet (see
the open questions of the
[roadmap](https://github.com/PfurtschellerP/ordo/blob/main/docs/roadmap.md)).
Requirements and design are in `docs/`, traced to code and tests by milestones `m0` to
`m89`.

### Platform

* Events that are signed, immutable and carry globally unique IDs; corrections are new
  events. Every event belongs to one compartment; a device receives only those its user
  may read, and health data is sealed end to end.
* Offline first: each device keeps its replica in SQLite in the browser's private file
  system and syncs over a WebSocket when there is a network. The app shell is kept on the
  device, so ORDO starts without a network.
* Server `ordo serve`: SQLite with versioned migrations, wrapped keys, health and readiness
  endpoints, metrics, post-quantum key exchange for sealed key grants.
* Login through OpenID Connect (Dex in the bundle) or local accounts; devices are paired
  once and can be blocked. Guests get access by QR code until their duty ends.
* Roles and permissions as Cedar policies; access follows the roles in an incident and
  the assignment to a UHS or unit, never a named person alone.

### For the incident command

* Incidents with phases (prepare, run, pause, close), the incident log kept by itself,
  and the command structure as a chart with leads and handovers.
* *Lage*: units and their status, UHS and treatment places, transports and hospitals.
* Aufträge with place, units and destination; reports from crews become Aufträge.
* The situation map with tactical symbols and drawings, prepared per incident and kept
  on the devices for use without a network. Its base map is made of areas cut from
  OpenStreetMap on the server, each listed and removable.
* Personal: the people of the incident with their roles, duty and pauses, read from
  registration cards (Meldekarten) by photo.

### For medical services

* Patients registered by triage tag, triage with the profile's references (PRIOR,
  mSTaRT) and its history, the care record from the German profile (FHIR
  Questionnaire), medical orders, transports and discharge.
* Registering a patient in a dialog from the patient list and its place plan:
  number and category, then straight into the record or on to the next patient, with or
  without a place (ADR-0123).
* The care record's forms in English, French and Spanish too, translated in the profile's
  Questionnaire with FHIR's own translation extension (ADR-0124).
* Handover between UHS, units and hospitals, also as a quick handover by code, and the
  record as a PDF/A-3 with its FHIR bundle attached.
* The crew's own workspace: their Aufträge, transports and patients.

### Using it

* German, English, French and Spanish, per person.
* EN 301 549 / WCAG 2.2 AA as the goal: themes for day, night and high contrast, the
  thumb side on phones, keyboard and screen reader support, vim keys if wanted.
* A notification centre for what needs attention now and what is new; conditions can be
  put off for ten minutes.
* Times are never ambiguous across midnight.

### Operating it

* One container image for amd64 and arm64, signed with cosign, with SLSA provenance and
  CycloneDX bills of materials; a Docker Compose bundle with Dex, Caddy and Garage.
* A demo script for a laptop or a local network (`deploy/demo/demo.sh`).
* Regional data lives in profiles, not in code; profiles for the German states are
  started.

[0.1.0]: https://github.com/PfurtschellerP/ordo/releases/tag/v0.1.0
[0.1.0-rc.1]: https://github.com/PfurtschellerP/ordo/releases/tag/v0.1.0-rc.1
