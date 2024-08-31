# Query workspace
Contains query related services and libraries.

## Spark

To query Spark through ODBC

Install unixodbc
```sh
sudo apt-get install unixodbc unixodbc-dev odbcinst
```

Download Spark ODBC driver from databricks https://www.databricks.com/spark/odbc-drivers-download

Install Spark ODBC driver dependencies

```sh
sudo apt-get install libsasl2-modules-gssapi-mit
```

Install the downloaded Spark ODBC deb package

```sh
sudo dpkg -i simbaspark_2.8.2.1013-2_amd64.deb
```

## Git submodules

Grab the `common` submodule with

```shell
git submodule update --init --recursive --remote --merge
```

## Dev environment
To start the needed service containers for development:
```
docker-compose up -d
```
To create a schema in Kafka:
1. Start a shell inside the Kafka container:
```sh
docker exec -it query-kafka-1 /bin/bash
```
2. Start a console producer for the `schemas` topic:
```sh
kafka-console-producer.sh --bootstrap-server localhost:19092 --topic schemas
```
3. Produce the schema (this example creates a schema with one field for each data type):
```json
{"id":1,"tenant_id":1,"revisions":[{"revision":1,"fields":[{"name":"number","data_type":"number","required":false},{"name":"text","data_type":"text","required":false},{"name":"boolean","data_type":"boolean","required":false},{"name":"timestamp","data_type":"timestamp","required":false}]}]}
```

## Subscriptions DB
Several services use a Postgres DB for managing and pushing events to subscribed clients.

### Migrations

Diesel is used to run migrations. The subscription api will by default run all migrations on startup.

## Testing
```
cargo t
```

## Docker images
To build docker images for the contained services:
```sh
./scripts/build.sh
```

## Run dependent services

A docker compose file can be found at https://gitlab.com/n-cube/common
