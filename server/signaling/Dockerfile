# Build from the repository root:
#   docker build -f server/signaling/Dockerfile -t opendesk-signaling .
FROM rust:1-slim AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
COPY server server
# The desktop app is a workspace member, but it is not needed here.
RUN sed -i '/apps\/desktop/d' Cargo.toml \
 && cargo build --release -p opendesk-signaling

FROM debian:stable-slim
RUN useradd --system --uid 10001 opendesk
COPY --from=build /src/target/release/opendesk-signaling /usr/local/bin/
USER opendesk
ENV OPENDESK_BIND=0.0.0.0:8080 RUST_LOG=info
EXPOSE 8080
HEALTHCHECK CMD ["/bin/sh", "-c", "exec 3<>/dev/tcp/127.0.0.1/8080"]
ENTRYPOINT ["opendesk-signaling"]
