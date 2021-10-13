# Query API
Implements an HTTP API to query a Clickhouse DB.

Query object structure is as described in [docs].

Can load config from a TOML file by setting env var `NCUBE_QUERY_API_CONFIG=/path/to/config.toml`

See `src/config.rs` for config fields.

## Endpoints:
```
POST /query/<schema_id>
```
Query the events of a schema.

`X-Tenant-Id` header should be set to the id of the tenant making the query request.

Body should contain a valid JSON query as described in [docs].

[docs]: https://gitlab.com/phaedra-analytics/docs/-/blob/master/query_api.md
