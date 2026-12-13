# syntax=docker/dockerfile:1.7

FROM rust:1-bookworm AS builder
WORKDIR /app

COPY rust-toolchain.toml Cargo.toml Cargo.lock ./
COPY contracts ./contracts
COPY backend ./backend
COPY content ./content

RUN cargo build --release --locked --bin wonderwilds-api

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --create-home --home-dir /app --uid 10001 wonderwilds

WORKDIR /app
COPY --from=builder /app/target/release/wonderwilds-api /usr/local/bin/wonderwilds-api
COPY --from=builder /app/backend/migrations /app/migrations

ENV WONDERWILDS_BIND_ADDR=0.0.0.0
ENV WONDERWILDS_PORT=3001
EXPOSE 3001

USER wonderwilds
ENTRYPOINT ["/usr/local/bin/wonderwilds-api"]
