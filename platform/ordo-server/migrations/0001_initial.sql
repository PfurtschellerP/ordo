-- The server's database at the first release, 0.1.0 (ADR-0004, ADR-0119). Every later change
-- is a new file; a database from before 0.1.0 is not adopted.

-- Events exactly as ordered: signed, and sealed in protected compartments.
CREATE TABLE events (
    incident TEXT NOT NULL,
    compartment TEXT NOT NULL,
    seq INTEGER NOT NULL,
    event BLOB NOT NULL,
    PRIMARY KEY (incident, compartment, seq)
) STRICT;

-- Data keys of the streams, wrapped with the master key.
CREATE TABLE data_keys (
    incident TEXT NOT NULL,
    compartment TEXT NOT NULL,
    key_id TEXT NOT NULL,
    wrapped BLOB NOT NULL,
    PRIMARY KEY (incident, compartment)
) STRICT;

-- Streams deleted at the end of their retention period (HELP-4, ADR-0071): their events and
-- data key are gone; this note keeps them from being written again and tells devices to
-- delete their copy.
CREATE TABLE deleted_streams (
    incident TEXT NOT NULL,
    compartment TEXT NOT NULL,
    deleted_ms INTEGER NOT NULL,
    PRIMARY KEY (incident, compartment)
) STRICT;

-- Server settings, e.g. its wrapped signing key.
CREATE TABLE settings (
    name TEXT PRIMARY KEY,
    value BLOB NOT NULL
) STRICT;

-- People who logged in with OpenID Connect (ADR-0038): the identity provider's subject maps
-- to a stable ORDO user ID; roles come from the provider's groups; `refresh` is the
-- provider's renewal token, wrapped with the master key (ADR-0040).
CREATE TABLE identities (
    issuer TEXT NOT NULL,
    subject TEXT NOT NULL,
    user_id TEXT NOT NULL UNIQUE,
    roles TEXT NOT NULL,
    refresh BLOB,
    PRIMARY KEY (issuer, subject)
) STRICT;

-- Display names (ORG-7): the identity provider's, stored at every login, and one the person
-- chose, which wins while it is set; and the language they chose for ORDO's interface
-- (I18N-1, ADR-0100), which follows them to every device (none: the device follows the
-- browser).
CREATE TABLE people (
    user_id TEXT PRIMARY KEY,
    provider_name TEXT,
    chosen_name TEXT,
    language TEXT
) STRICT;

-- Organisation roles granted in ORDO (ORG-9), each optionally until a time (ms since the
-- Unix epoch). Roles from the configuration are not stored.
CREATE TABLE organisation_roles (
    user_id TEXT NOT NULL,
    role TEXT NOT NULL,
    valid_until INTEGER,
    granted_by TEXT NOT NULL,
    granted_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, role)
) STRICT;

-- Paired devices and their public keys; their name chosen at pairing (ORG-8); the end of
-- their login (ADR-0040); when they were revoked (SEC-4): revoked devices are refused for
-- good; and when they last connected (ORG-14): devices unused for 30 days are removed as if
-- revoked, counting from their pairing until they first connect.
CREATE TABLE devices (
    device_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    public_key BLOB NOT NULL,
    paired_ms INTEGER NOT NULL,
    valid_until INTEGER,
    revoked_ms INTEGER,
    name TEXT,
    last_seen_ms INTEGER
) STRICT;

-- Helpers without an account (ADR-0077): a guest ID for one incident, until when their
-- access lasts (their end of duty), and who made them. Their one-time codes are kept only as
-- SHA-256 hashes, valid once until `expires_ms`.
CREATE TABLE guests (
    user_id TEXT PRIMARY KEY,
    incident TEXT NOT NULL,
    until_ms INTEGER NOT NULL,
    created_by TEXT NOT NULL,
    created_ms INTEGER NOT NULL
) STRICT;

CREATE TABLE guest_codes (
    hash BLOB PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES guests (user_id),
    expires_ms INTEGER NOT NULL,
    used_ms INTEGER
) STRICT;

-- Attachments (ADR-0033): the stream each one belongs to; the encrypted bytes are in the
-- object store, named by their BLAKE3 hash.
CREATE TABLE blobs (
    hash TEXT NOT NULL,
    incident TEXT NOT NULL,
    compartment TEXT NOT NULL,
    size INTEGER NOT NULL,
    stored_ms INTEGER NOT NULL,
    PRIMARY KEY (hash, incident, compartment)
) STRICT;

-- Profile pictures per source: `ordo` (uploaded), `provider` (the identity provider's
-- `picture`), `gravatar` (ADR-0047).
CREATE TABLE avatars (
    user_id TEXT NOT NULL,
    source TEXT NOT NULL,
    image BLOB NOT NULL,
    updated_ms INTEGER NOT NULL,
    PRIMARY KEY (user_id, source)
) STRICT;
