FROM rust:1.83.0-slim-bookworm AS build
RUN apt-get update -y && apt-get install build-essential pkg-config libssl-dev libpq-dev \
    unixodbc unixodbc-dev -y \
    zlib1g-dev libsasl2-dev libzstd-dev libsasl2-dev \
    libcurl4-openssl-dev -y
WORKDIR /usr/src/query
COPY . .
RUN cargo build --workspace --exclude forwarder --target x86_64-unknown-linux-gnu --release --bins

FROM debian:bookworm-slim
RUN apt-get update -y && apt-get install ca-certificates libpq-dev \
    unixodbc unixodbc-dev libsasl2-modules-gssapi-mit unzip wget \
    libssl-dev zlib1g-dev libsasl2-dev libzstd-dev libsasl2-dev libcurl4-openssl-dev -y
RUN wget -q https://databricks-bi-artifacts.s3.us-east-2.amazonaws.com/simbaspark-drivers/odbc/2.8.2/SimbaSparkODBC-2.8.2.1013-Debian-64bit.zip \
    && unzip -q SimbaSparkODBC-2.8.2.1013-Debian-64bit.zip -d simba \
    && dpkg -i simba/simbaspark_2.8.2.1013-2_amd64.deb \
    && rm -r simba
COPY --from=build /usr/src/query/target/x86_64-unknown-linux-gnu/release/subscription_api /usr/local/bin/subscriptiond
COPY --from=build /usr/src/query/target/x86_64-unknown-linux-gnu/release/query_api /usr/local/bin/queryd
