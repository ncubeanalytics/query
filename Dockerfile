FROM rust:1.63.0-slim-bullseye AS build
RUN apt-get update -y && apt-get install build-essential pkg-config libssl-dev -y
WORKDIR /usr/src/query
COPY . .
RUN cargo build --target x86_64-unknown-linux-gnu --release --bins

FROM debian:bullseye-slim
RUN apt-get update -y && apt-get install ca-certificates -y
COPY --from=build /usr/src/query/target/x86_64-unknown-linux-gnu/release/subscription_api /usr/local/bin/subscriptiond
COPY --from=build /usr/src/query/target/x86_64-unknown-linux-gnu/release/query_api /usr/local/bin/queryd
