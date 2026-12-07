# syntax=docker/dockerfile:1

# ---- build stage: compiles every service binary of the workspace ----
FROM rust:1-bookworm AS builder
WORKDIR /build
COPY src ./src
COPY tools ./tools
COPY tests ./tests
WORKDIR /build/src
# Cache mounts keep the cargo registry and target dir between builds.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/build/build \
    cargo build --release --locked -p hyunasf-db-service -p hyunasf-game-service \
    && mkdir -p /out \
    && cp ../build/release/hyunasf-db-service ../build/release/hyunasf-game-service /out/

# ---- runtime stage: one small image containing all service binaries ----
FROM debian:bookworm-slim AS runtime
RUN useradd --system --uid 10001 --create-home hyunasf
COPY --from=builder /out/ /usr/local/bin/
USER hyunasf
WORKDIR /home/hyunasf
