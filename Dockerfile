# syntax=docker/dockerfile:1
# One production image: the Rust binary with the web UI embedded. No Node at runtime.
# `make docker-build` and scripts/pi-remote.sh always pass the real versions from
# rust-toolchain.toml and .node-version (the single source); these defaults only keep a
# bare `docker build .` working and must match them.
ARG RUST_VERSION=1.100.0
ARG NODE_MAJOR=24

FROM node:${NODE_MAJOR}-bookworm-slim AS web
ENV COREPACK_ENABLE_DOWNLOAD_PROMPT=0 CI=true
RUN corepack enable
WORKDIR /src/web
COPY web/package.json web/pnpm-lock.yaml web/.npmrc ./
RUN --mount=type=cache,id=dayplan-pnpm,target=/root/.local/share/pnpm/store \
    pnpm install --frozen-lockfile
COPY web/ ./
RUN pnpm build

FROM rust:${RUST_VERSION}-bookworm AS build
ARG TARGETARCH
ARG CARGO_BUILD_JOBS=2
# Packages to build; the server is the only shipped binary. Extra `-p <crate>` entries let CI-less
# validation prove that a not-yet-linked crate (and its native deps) builds in this exact image.
ARG CARGO_PACKAGES="-p dayplan-server"
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY --from=web /src/web/dist web/dist
RUN --mount=type=cache,id=dayplan-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=dayplan-target-${TARGETARCH},target=/src/target \
    cargo build --release --locked ${CARGO_PACKAGES} \
    && cp target/release/dayplan-server /dayplan-server

# Writable state directory prepared here because the runtime image has no shell/mkdir.
RUN mkdir -p /rootfs/data/storage /rootfs/data/auth

# glibc runtime (matches the build image), CA certificates, no shell, non-root (uid 65532).
# Read-only-rootfs compatible: the only writable path is the /data volume (local storage + credentials).
# No HEALTHCHECK: distroless has no shell or curl, so health is checked from outside via GET /healthz.
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /dayplan-server /usr/local/bin/dayplan-server
COPY --from=build --chown=65532:65532 /rootfs/data /data
ENV DAYPLAN_BIND=0.0.0.0:8080 \
    DAYPLAN_LOCAL_DIR=/data/storage \
    DAYPLAN_AUTH_DIR=/data/auth
VOLUME /data
EXPOSE 8080
USER nonroot
ENTRYPOINT ["/usr/local/bin/dayplan-server"]
