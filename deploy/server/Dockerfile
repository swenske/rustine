# syntax=docker/dockerfile:1
# Build from the repository root:
#   docker build -f deploy/server/Dockerfile -t rustine-server .

FROM rust:1.100.0-trixie AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p rustine-server \
 && cp target/release/rustine-server /usr/local/bin/rustine-server

FROM debian:trixie-slim
# hadolint ignore=DL3008
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home-dir /data --no-create-home rustine \
 && mkdir /data && chown rustine:rustine /data
COPY --from=build /usr/local/bin/rustine-server /usr/local/bin/rustine-server
# hadolint ignore=DL3066
USER rustine
ENV RUSTINE_DATA=/data \
    RUSTINE_LISTEN=0.0.0.0:7425
VOLUME /data
EXPOSE 7425
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["rustine-server", "healthcheck"]
ENTRYPOINT ["rustine-server"]
