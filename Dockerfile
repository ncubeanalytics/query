FROM rust:1.79.0-slim-bookworm AS build
RUN apt-get update -y && apt-get install build-essential pkg-config libssl-dev libpq-dev unixodbc unixodbc-dev -y
WORKDIR /usr/src/query
COPY . .
RUN cargo build --workspace --exclude forwarder --target x86_64-unknown-linux-gnu --release --bins

FROM debian:bookworm-slim
RUN apt-get update -y && apt-get install ca-certificates libpq-dev unixodbc unixodbc-dev -y
COPY --from=build /usr/src/query/target/x86_64-unknown-linux-gnu/release/subscription_api /usr/local/bin/subscriptiond
COPY --from=build /usr/src/query/target/x86_64-unknown-linux-gnu/release/query_api /usr/local/bin/queryd
