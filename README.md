# Query workspace
Contains query related services and libraries.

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
`sqx-cli` is used to manage and run migrations. Install it:
```sh
cargo install sqlx-cli
```
For `sqlx` to know which DB to migrate create a `.env` file containing the connection string:
```sh
# this is the connection string for the dev docker-compose Postgres db
echo "DATABASE_URL=postgres://subscription:postgres@localhost:15432/subscription_dev" > .env
```
To run migrations:
```sh
sqlx migrate run
```

To add a migration:
```sh
# -r is to create down file too
sqlx migrate add -r <migration_name>
# then edit the created up/down files found in the migrations dir
```

## Testing
```
cargo t
```

## Docker images
To build docker images for the contained services:
```sh
# query api
docker build --rm -t ncube_query_api:latest -f Dockerfile.query_api .

# subscription api
docker build --rm -t ncube_subscription_api:latest -f Dockerfile.subscription_api .
```
