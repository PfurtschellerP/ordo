# Build environment of the fuzz targets (ADR-0059): OSS-Fuzz's Rust builder with nightly
# Rust and cargo-fuzz. Pinned by digest; Dependabot keeps it current.
FROM gcr.io/oss-fuzz-base/base-builder-rust:v1@sha256:3ed8bf79986e2c6b008d871c387303c9f9a01d21f92a559dc5e4ce17ea5a2ef8
RUN apt-get update -qq && apt-get install -y -qq zip >/dev/null && rm -rf /var/lib/apt/lists/*
# The image's own nightly (Rust 1.91) is older than the workspace's rust-version; this one
# is pinned by date. Raise it when the workspace's rust-version passes it.
ENV RUSTUP_TOOLCHAIN=nightly-2026-11-25
RUN rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal
COPY . $SRC/ordo
WORKDIR $SRC/ordo
COPY .clusterfuzzlite/build.sh $SRC/
