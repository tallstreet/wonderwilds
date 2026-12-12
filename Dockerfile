FROM rust:1.99-bookworm AS builder
WORKDIR /app
COPY . .
RUN cargo build --release -p wonderwilds-api --locked

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
 && curl -fsSL https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem \
      -o /etc/ssl/certs/rds-global-bundle.pem \
 && apt-get purge -y curl && apt-get autoremove -y && rm -rf /var/lib/apt/lists/* \
 && useradd -r -u 10001 wonderwilds
COPY --from=builder /app/target/release/wonderwilds-api /usr/local/bin/wonderwilds-api
USER wonderwilds
EXPOSE 3001
ENTRYPOINT ["/usr/local/bin/wonderwilds-api"]
