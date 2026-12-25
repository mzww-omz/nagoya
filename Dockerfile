# syntax=docker/dockerfile:1

# Nagoya server image (v0.8.0): multi-stage Rust build producing a
# minimal runtime image with the `nagoya` binary. The legacy Rijndael
# provider helper (stable score submission) is NOT included; mount or
# copy it separately and set NAGOYA_RIJNDAEL_PROVIDER (ADR-0013).
#
# Build:  docker build -t nagoya:latest .
# Run:    docker run -p 8080:8080 -e NAGOYA_DATABASE_URL=... nagoya:latest

FROM rust:1.100-slim-bookworm AS build
WORKDIR /app

# Dependency layer: manifest + lockfile first for cache efficiency.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY tools/osu-stable-opener ./tools/osu-stable-opener
COPY tools/osu-stable-opener-macos ./tools/osu-stable-opener-macos
COPY migrations ./migrations
RUN cargo build --locked --release -p nagoya-server

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libssl3 curl \
    && rm -rf /var/lib/apt/lists/*

# Unprivileged runtime user; configuration and data directories are
# mounted in by the operator. The data directory is owned by the runtime
# user so media/replay volumes work without a root entrypoint.
RUN useradd --system --uid 10001 --create-home nagoya \
    && mkdir -p /home/nagoya/data \
    && chown -R nagoya:nagoya /home/nagoya
USER nagoya
WORKDIR /home/nagoya

COPY --from=build /app/target/release/nagoya /usr/local/bin/nagoya

ENV NAGOYA_BIND=0.0.0.0:8080
EXPOSE 8080

# Liveness probe against the plain-text /health endpoint (v0.8.0).
# Assumes the container listens on port 8080; override with
# `docker run --health-cmd=...` when NAGOYA_BIND uses another port.
# Readiness (/ready) depends on the storage backend and should be
# checked by the orchestrator against the mounted database.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/health || exit 1

ENTRYPOINT ["nagoya"]
CMD ["run"]
