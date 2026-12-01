---
status: accepted
date: 2026-12-01
---

# A clean start for the first pre-alpha

## Context and Problem Statement

Before 0.1.0, ORDO kept reading data of its own earlier versions: reports of the module
`reports` from before Aufträge (ADR-0075, ADR-0081), linked Aufträge from before several
units shared one (`follows`, ADR-0085), moves of patients from before handovers
(`patients.moved`, ADR-0087), payloads of older schema versions, protocol versions back
to sync 1.4, and ten database migrations. Only test and demo data were ever written with
them. The product owner decided on 2026-12-01: nothing is migrated into the first
pre-alpha; migrations start after it.

## Considered Options

1. Remove every path that reads older data, and start all versions at 1.
2. Keep them, as they cost little.

## Decision Outcome

Chosen: option 1.

* Code that only reads data of earlier versions goes: the module `reports`, `follows`,
  `patients.moved` and its `Stay::Moved`, photos without an attachment.
* Every event kind and the contracts start at schema version 1, the sync protocol and the
  HTTP API at 1.0, without readers of anything older. The device's stored replica and
  pairing data count on (formats 3 and 2), so a device recognises data written before
  0.1.0, removes it and says so.
* The server's database starts from one migration.
* Data written before 0.1.0 is not read: a server and its devices start empty (the demo is
  reset, its certificate kept). Devices pair again.
* From 0.1.0 on, a change to a stored format raises its version and keeps the reader of
  the old one, and the database changes only by new migrations.

### Consequences

* Good, because the first release fixes formats that carry no history, and the code reads
  only what it writes.
* Bad, because test and demo data from before 0.1.0 is lost.

## More Information

[ADR-0075](0075-reports-recorded-in-dispatch.md), [ADR-0081](0081-one-einsatzauftrag.md),
[ADR-0085](0085-several-units-on-one-einsatzauftrag.md) and [ADR-0087](0087-patients-travel-between-units.md)
described the paths removed here.
