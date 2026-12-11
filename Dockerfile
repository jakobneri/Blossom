# Blossom als ein Container: blossomd mit eingebetteter Webapp.
#   docker build -t blossom .            (oder fertiges Image: ghcr.io/jakobneri/blossom)
# Build-Args: INSTALL_GRAPHIFY=1 (Code-Graphen aus GitHub bauen, +~300 MB)

FROM node:22-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
RUN npm run build

FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
COPY --from=web /src/web/dist web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release -p blossomd && cp target/release/blossomd /blossomd

FROM debian:bookworm-slim AS runtime-base
ARG INSTALL_GRAPHIFY=0
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl git gosu \
    && if [ "$INSTALL_GRAPHIFY" = "1" ]; then \
         apt-get install -y --no-install-recommends python3 python3-venv \
         && python3 -m venv /opt/blossom/graphify \
         && /opt/blossom/graphify/bin/pip install --no-cache-dir graphifyy; \
       fi \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --home /data --shell /usr/sbin/nologin blossom \
    && install -d -o blossom -g blossom /data
COPY deploy/embed/fetch-model.sh /usr/local/bin/blossom-fetch-model
COPY deploy/docker/entrypoint.sh /usr/local/bin/blossom-entrypoint
VOLUME /data
EXPOSE 8081
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s \
    CMD curl -fsS http://127.0.0.1:8081/health || exit 1
ENTRYPOINT ["blossom-entrypoint"]
CMD ["blossomd", "--config", "/data/config.toml"]

# Release-Image aus den vorgebauten Cross-Binaries (dist/<arch>/blossomd), ohne Rust-Build.
FROM runtime-base AS prebuilt
ARG TARGETARCH
COPY dist/${TARGETARCH}/blossomd /usr/local/bin/blossomd

# Standard-Ziel: aus dem Quellcode bauen.
FROM runtime-base AS source
COPY --from=build /blossomd /usr/local/bin/blossomd
