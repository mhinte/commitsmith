# syntax=docker/dockerfile:1
# Builds the PWA and the server, then packs both into a slim runtime image.
# STATUS: unverified — this image has not been built or run yet (no Docker
# daemon on the dev host) and CI has no job for it. Its two build commands
# (npm run build, cargo build --release --locked -p commitsmith-server) are
# covered by the gate. See README "Betrieb im LAN" for run command, mounts,
# git identity/ownership notes and how to pass extra flags such as --allowed-host.

FROM node:22-bookworm-slim AS web
WORKDIR /src/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY frontend/ ./
RUN npm run build

FROM rust:1-bookworm AS server
WORKDIR /src/backend
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/crates ./crates
RUN cargo build --release --locked -p commitsmith-server

FROM debian:bookworm-slim AS runtime
# git is the only program the server runs; ca-certificates for https remotes
# that a repository may already have configured.
RUN apt-get update \
    && apt-get install -y --no-install-recommends git ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --uid 1000 commitsmith
COPY --from=server /src/backend/target/release/commitsmith-server /app/commitsmith-server
COPY --from=web /src/frontend/dist /app/web
WORKDIR /app
USER commitsmith
EXPOSE 8787
# Mount the token file and the repositories; everything else is optional.
#   -v "$HOME/.config/commitsmith/token:/run/secrets/commitsmith-token:ro"
#   -v /path/to/repos:/repos
CMD ["--host", "0.0.0.0", "--port", "8787", "--repos", "/repos", "--token-file", "/run/secrets/commitsmith-token"]
ENTRYPOINT ["/app/commitsmith-server"]
