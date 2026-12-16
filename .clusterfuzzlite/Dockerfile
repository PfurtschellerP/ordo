# Build environment of the fuzz targets (ADR-0059): OSS-Fuzz's Rust builder with nightly
# Rust and cargo-fuzz. Pinned by digest; Dependabot keeps it current.
FROM gcr.io/oss-fuzz-base/base-builder-rust:v1@sha256:6072f424973a05557fb93f96fd4ea6472278fe6b585a73843d363d24cad951de
RUN apt-get update -qq && apt-get install -y -qq zip >/dev/null && rm -rf /var/lib/apt/lists/*
# The image's own nightly (Rust 1.91) is older than the workspace's rust-version; this one
# is pinned by date. Raise it when the workspace's rust-version passes it.
ENV RUSTUP_TOOLCHAIN=nightly-2026-11-25
RUN rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal
COPY . $SRC/ordo
WORKDIR $SRC/ordo
COPY .clusterfuzzlite/build.sh $SRC/
