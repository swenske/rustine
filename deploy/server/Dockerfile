# syntax=docker/dockerfile:1
# Build from the repository root:
#   docker build -f deploy/server/Dockerfile -t rustine-server .

FROM rust:1-trixie AS build
WORKDIR /src
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p rustine-server \
 && cp target/release/rustine-server /usr/local/bin/rustine-server

FROM debian:trixie-slim
RUN useradd --system --uid 10001 --home-dir /data --no-create-home rustine \
 && mkdir /data && chown rustine:rustine /data
COPY --from=build /usr/local/bin/rustine-server /usr/local/bin/rustine-server
USER rustine
ENV RUSTINE_DATA=/data \
    RUSTINE_LISTEN=0.0.0.0:7425
VOLUME /data
EXPOSE 7425
ENTRYPOINT ["rustine-server"]
