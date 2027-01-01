# syntax=docker/dockerfile:1
# Portable multi-stage container build for FoundryKit-native DayPlan (Linux ARM64 and AMD64).
# Single binary with embedded web UI, non-root distroless runtime, read-only rootfs compatible.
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
ENV CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS}
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates crates
COPY --from=web /src/web/dist web/dist
RUN --mount=type=cache,id=dayplan-cargo-registry,target=/usr/local/cargo/registry \
    --mount=type=cache,id=dayplan-cargo-git,target=/usr/local/cargo/git \
    --mount=type=cache,id=dayplan-target-${TARGETARCH},target=/src/target \
    cargo build --release --locked -p dayplan-server \
    && cp target/release/dayplan-server /app-server

RUN mkdir -p /rootfs/data/db

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /app-server /usr/local/bin/app-server
COPY --from=build --chown=65532:65532 /rootfs/data /data
ENV FOUNDRY_APP_NAME=dayplan \
    FOUNDRY_BIND=0.0.0.0:8080 \
    FOUNDRY_DATA_DIR=/data
VOLUME /data
EXPOSE 8080
USER nonroot
ENTRYPOINT ["/usr/local/bin/app-server"]
