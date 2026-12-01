---
status: accepted
date: 2026-12-01
---

# A map base of several areas

## Context and Problem Statement

[ADR-0062](0062-map-region-per-incident.md) gives each incident one map region: a new cut
replaces the old one. The product owner tested it on 2026-12-01 and found three problems:

* The page shows only the last cut. Nobody can see which parts of the map were fetched
  before, or take one back.
* An incident often needs more than one place: the scene and a hospital, two ends of a
  route. One circle around all of them is large and mostly empty.
* After two overlapping cuts, the map missed tiles at some zoom levels. The server sent no
  `Cache-Control` and no `ETag`, so a browser could reuse parts of the old file from its
  cache next to parts of the new one. The device's offline copy was saved once and never
  replaced, so a device could also keep showing the first cut.

## Considered Options

* Several areas per incident, listed and removed one by one; the server serves their union
  as one file
* Several areas, each served as its own file and shown as its own map source
* One region as before, with the page showing its circle on a map

## Decision Outcome

Chosen option: "Several areas per incident, served as their union", decided with the
product owner on 2026-12-01. The map keeps one source, so the map glue, the offline copy and
the ticket stay as they are. Overlapping areas share their tiles, so nothing is fetched or
stored twice on the device. It amends ADR-0062; who cuts, the source and the tickets stay.

* **Areas:** a cut adds an area (centre, radius, and the place's name from the address
  search, if one was chosen). The server keeps each area's tiles in a file of its own
  (`maps/<incident ULID>/<area ULID>.pmtiles`, with its centre, radius, name and time next
  to it).
* **Union:** after each cut or removal, the server writes one file from the tiles of all
  areas (`maps/<incident ULID>.pmtiles`). Where areas overlap, the newest area's tile is
  used. It reads only local files, so this takes seconds. Without areas, there is no file.
* **Removing:** the incident command removes an area by its ID (`removeMapArea`); the
  others stay.
* **Freshness:** the server sends `Cache-Control: no-store` and an `ETag` of the union's
  time and size. PMTiles notices a new `ETag` and reads the new file. A device replaces its
  offline copy when the server's `ETag` differs, and drops it when the server has no file.
* **Protocol** (sync 1.0, before 0.1.0, [ADR-0119](0119-a-clean-start-for-the-first-pre-alpha.md)):
  `mapRegion` lists the areas; `cutMapRegion` may carry the place's name; `removeMapArea`
  is new.

### Consequences

* Good, because the page shows every area with its place, radius, size and time, and each
  can be taken back.
* Good, because a map base can cover several places of an incident without one large
  circle.
* Good, because a device never mixes two versions of the file.
* Bad, because the server stores the tiles of overlapping areas twice, once per area, and
  writes the union again after each change.
* Neutral: areas of one incident may come from builds of the world map of different days;
  each tile comes whole from one of them.

## More Information

[ADR-0057](0057-map-region-cut-on-the-server.md), [ADR-0062](0062-map-region-per-incident.md),
[ADR-0065](0065-map-editing-in-preparation.md), [spec/sync/protocol.md](../../spec/sync/protocol.md).
