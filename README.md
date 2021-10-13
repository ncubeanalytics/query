# Query workspace
Contains query related services and libraries.

## Subscriptions DB
Several services use a Postgres DB for managing and pushing events to subscribed clients.

### Migrations
`sqx-cli` is used to manage and run migrations. Install it:
```sh
cargo install sqlx-cli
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
