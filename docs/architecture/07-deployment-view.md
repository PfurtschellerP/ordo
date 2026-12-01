# 7. Deployment view

> Part of the [ORDO architecture](README.md) (arc42).

ORDO stays **one program** (a modular monolith), but is built from the start to run
well in containers and orchestrators. Small setups get one file; large setups get the
same program, scaled out.

## 7.1 Cloud-ready by design

| Principle | How ORDO does it |
|---|---|
| Configuration | Environment variables or a config file; nothing baked into the image |
| State | Only in the database and file/object storage; the process itself is stateless |
| Logs | Structured JSON to stdout |
| Health | `/healthz` (alive), `/readyz` (database reachable, migrations done) |
| Observability | Prometheus metrics at `/metrics`; optional OpenTelemetry tracing |
| Shutdown | Graceful on `SIGTERM`: stop accepting, tell devices to reconnect elsewhere, finish writes |
| Migrations | Automatic on start (single instance) or as a separate `ordo migrate` job (cluster) |
| Files | Map tiles, attachments, backups: local directory **or** S3-compatible object storage |
| Secrets | Environment or mounted files (Docker / Kubernetes secrets); external key management later |

## 7.2 Container image

- Static binary in a minimal image (`scratch` / distroless): no shell, non-root,
  read-only file system, roughly 20–30 MB.
- Multi-architecture: `linux/amd64` and `linux/arm64` (Raspberry Pi, ARM servers).
- Published with every release, signed (cosign), with a software bill of materials
  ([ADR-0043](../adr/0043-supply-chain.md); the bills are made on every build already).

## 7.3 Deployment options

| Option | Setup | Typical use |
|---|---|---|
| **Single binary** | `ordo serve` + SQLite file; systemd unit | One organisation, mini PC / Raspberry Pi |
| **Compose — minimal** | ORDO (SQLite on a volume) + Caddy for automatic TLS | One organisation or district |
| **Compose — full** | ORDO + PostgreSQL + Caddy | District / county, several organisations |
| **Kubernetes** (Helm, later) | Several ORDO replicas + PostgreSQL (e.g. CloudNativePG) + ingress + object storage | Hosted service, large regions |
| **Edge** (later) | Same binary on a mini PC in the command vehicle | Scenes without internet |

## 7.4 Scaling out

- **SQLite mode:** exactly one instance, by design.
- **PostgreSQL mode:** any number of stateless instances behind a load balancer.
  Devices connect to any instance. New events are passed between instances via
  PostgreSQL `LISTEN/NOTIFY`, so no extra message broker is needed. A broker (e.g. NATS)
  only if measurements ever show a need.
- **Ordering stays correct** with many instances: sequence numbers are assigned inside a
  database transaction per incident.
- **Splitting later without rewriting:** the binary can run selected roles
  (`ordo serve --roles api,sync`, `ordo worker` for reports, retention, adapters). We
  split into separate services only if measurements show it is worth it.

Every record carries an `organisation_id` from day one (multi-tenancy).

## 7.5 Current implementation

| Part | State |
|---|---|
| `ordo serve` (`platform/ordo-server`) | WebSocket sync at `/sync`, SQLite storage, `/healthz`, `/readyz`, `/metrics`, JSON logs, graceful shutdown |
| Container image (`deploy/Containerfile`) | Static binary on distroless, non-root (65532), read-only file system possible, built-in health check |
| Compose — minimal (`deploy/compose/minimal/`) | ORDO + Dex + Caddy (automatic HTTPS); optionally Garage for attachments (`compose.garage.yaml`, `deploy/garage/`) |
| Compose — full, Helm, multi-arch release images | Planned |

### 7.5.1 Design items

#### Environment configuration
`dsn~environment-configuration~1`

`ordo serve` reads all settings from environment variables (`ORDO_SERVER_NAME`, `ORDO_LISTEN`, `ORDO_DATA_DIR`, `ORDO_MASTER_KEY_FILE`, `ORDO_SEED_FILE`, `ORDO_PROTECTED`, `ORDO_APP_DIR`, `ORDO_POLICY_DIR`, `ORDO_OIDC_ISSUER`, `ORDO_OIDC_CLIENT_ID`, `ORDO_OIDC_CLIENT_SECRET_FILE`, `ORDO_PUBLIC_URL`, `ORDO_ACCESS_TIMEOUT_HOURS`, `ORDO_PEOPLE_RETENTION_DAYS`, `ORDO_ADMINS`, `ORDO_GRAVATAR`, `ORDO_GEOCODER`, `ORDO_GEOCODER_COUNTRIES`, `ORDO_MAX_BLOB_MB`, `ORDO_S3_BUCKET`, `ORDO_S3_ENDPOINT`, `ORDO_S3_REGION`, `ORDO_S3_ACCESS_KEY_ID`, `ORDO_S3_SECRET_ACCESS_KEY_FILE`, `ORDO_LOG_FORMAT`); secrets are read from files so they can be mounted as container secrets. Nothing is baked into the image.

Covers:

* [req~ops-7~1](../requirements/07-quality.md#ops-7--external-configuration)

Needs: impl, itest

Tags: must, m2

#### Store before send
`dsn~store-before-send~1`

The database schema is versioned: numbered SQL migrations in
`platform/ordo-server/migrations`, embedded in the binary and applied by sqlx at start, each
once, with a checksum. A server refuses to start if a released migration was changed. The
schema of 0.1.0 is one migration; a database from before it is not adopted, and the server
says so at start ([ADR-0119](../adr/0119-a-clean-start-for-the-first-pre-alpha.md)). A
PostgreSQL mode will bring its own migrations.

For every message the server lets the hub decide, stores all resulting changes (new events, new keys) in one SQLite transaction, and only then sends the resulting messages — while the hub is still locked, so every device receives deliveries in sequence order. If storing fails, nothing is sent and the server stops so that it is restarted; devices still have the events in their outbox and send them again.

Covers:

* [req~off-3~1](../requirements/07-quality.md#off-3--automatic-sync)

Needs: impl, itest

Tags: must, m2

#### Wrapped keys at rest
`dsn~wrapped-keys-at-rest~1`

The server stores data keys and its own signing key only wrapped with the master key (XChaCha20-Poly1305, labelled per key), and events exactly as ordered, so clinical payloads stay sealed in the database. The master key comes from a file outside the database; without it, stored keys cannot be opened and the server refuses to start.

Covers:

* [req~sec-10~2](../requirements/07-quality.md#sec-10--health-data-protection)

Needs: impl, itest

Tags: must, m2

## 7.6 Performance and availability

### 7.6.1 Measured throughput (SQLite)

Server path per message: decode, verify signature, check rights and sealing, order, hash
chain, store in one SQLite transaction (WAL, `synchronous = FULL`, so every commit is on
disk). Benchmark: `platform/ordo-server/benches/throughput.rs` (`cargo bench -p ordo-server`), 5,000 events, 2026-11-08,
on a desktop with a rotating hard disk (a conservative case; SSDs are much faster):

| Events per message | Events/s |
|---|---|
| 1 | ~1,100 |
| 10 | ~6,700 |
| 100 | ~16,300 |

A large mass-casualty incident (500 patients, 100 units) produces perhaps tens of
thousands of events over hours, with peaks of tens per second. SQLite on one disk has
more than an order of magnitude of headroom. Storage is therefore not the first
bottleneck.

### 7.6.2 Known bottlenecks of the prototype

| Bottleneck | Plan |
|---|---|
| The hub keeps all events of all streams in memory | Load streams on demand; keep only chain head and recent events in memory |
| The patient-count deriver recomputes from all events (O(n²) over an incident) | Incremental projections; snapshots |
| One transaction per message | Group commit: collect messages for a few milliseconds and commit together |
| One server process per installation in SQLite mode | PostgreSQL mode for several instances (OPS-9) |

### 7.6.3 Availability

ORDO is local-first, which changes what "highly available" has to mean:

- **At the scene,** work continues when the server is unreachable: devices record into
  their outbox and sync later. A short server outage costs no data and blocks no one.
  The edge server in the command vehicle (later) keeps devices at the scene in sync
  without any external server.
- **Sharing between organisations** waits for the server and catches up afterwards.
- **For installations that need a highly available server** (district, hosted service),
  the path is the PostgreSQL mode ([ADR-0004](../adr/0004-sqlite-default-postgresql-optional.md)):
  several stateless ORDO instances on a replicated PostgreSQL (e.g. CloudNativePG or
  Patroni) with automatic failover.
- **For single installations,** SQLite stays the default. Disaster recovery comes from
  backups of the database file and the master key; continuous replication of the SQLite
  file to another machine or S3 storage (e.g. Litestream) is an option.

SQLite is therefore not an intermediate step to be replaced, but the right tool for one
organisation; PostgreSQL is added for high availability and scale. Both sit behind the
same storage interface in `ordo-server`.

## 7.7 Releases and how to verify them

A release is built only by CI from a version tag (`.github/workflows/release.yml`,
[ADR-0043](../adr/0043-supply-chain.md)). It contains:

- the server image `ghcr.io/pfurtschellerp/ordo:<version>`, signed keyless with cosign
  (Sigstore), with an SLSA build provenance attestation and its CycloneDX bill of
  materials as a signed attestation;
- the web app as `ordo-app-<version>.tar.gz`, with provenance and bill of materials;
- both bills of materials as files of the GitHub release.

The tag must name the version in `Cargo.toml` (`v0.1.0` for `0.1.0`), and `CHANGELOG.md`
must have a section for it; that section becomes the release notes. Versions before 1.0.0
and those with a suffix (`-rc.1`) are marked as pre-releases. Started by hand (*Run
workflow*), the same workflow is a dry run: it builds and smoke-tests both images and the
web app with its bill of materials, but pushes, signs, attests and publishes nothing.

Before running a release, check that it was built by this repository's release workflow:

```sh
# The image signature (Sigstore transparency log)
cosign verify ghcr.io/pfurtschellerp/ordo:<version> \
  --certificate-identity-regexp '^https://github.com/PfurtschellerP/ordo/\.github/workflows/release\.yml@refs/tags/v' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com

# Provenance and bill of materials (GitHub CLI)
gh attestation verify oci://ghcr.io/pfurtschellerp/ordo:<version> --repo PfurtschellerP/ordo
gh attestation verify oci://ghcr.io/pfurtschellerp/ordo:<version> --repo PfurtschellerP/ordo \
  --predicate-type https://cyclonedx.org/bom
gh attestation verify ordo-app-<version>.tar.gz --repo PfurtschellerP/ordo
```

Use the image by its digest (`@sha256:…`) in production, so what runs is exactly what was
verified. The repository's security practices are checked weekly by the OpenSSF Scorecard
(`.github/workflows/scorecard.yml`).

### Design item

#### Signed releases
`dsn~signed-releases~1`

The release workflow runs on a version tag only. One job builds and pushes the server
image, signs its digest with cosign (keyless, the workflow's OpenID Connect identity),
and attests SLSA provenance and the bill of materials, stored in the registry and with
GitHub. A second job builds the web app archive and attests provenance and bill of
materials for it. A third creates the GitHub release with the archive and both bills.
The bills are checked before they are attested (`tests/sbom/check_sbom.py`). Signing
identity and verification commands are in this section.

Covers:

* [req~sec-16~1](../requirements/07-quality.md#sec-16--signed-releases-with-provenance)

Needs: itest

Tags: should

