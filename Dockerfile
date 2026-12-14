# syntax=docker/dockerfile:1
# --- web UI ---
FROM node:22-alpine AS web
WORKDIR /web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

# --- Rust backend (embeds web/dist) ---
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY --from=web /web/dist web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release -p portal-server && cp target/release/portal-server /portal-server

# --- runtime ---
FROM gcr.io/distroless/cc-debian12
COPY --from=build /portal-server /portal-server
ENV PORTAL_IN_DOCKER=1 PORTAL_ADDR=0.0.0.0:8080 PORTAL_DATA=/data
VOLUME /data
EXPOSE 8080
ENTRYPOINT ["/portal-server"]
