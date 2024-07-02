# Query API
Implements an HTTP API to query an analytics backend. Supports Clikchouse and Azure SQL Data Warehouse.

## Endpoints:
```
POST /query/<schema_id>
```
Query the events of a schema.

Body should contain a valid JSON query as described in [docs].

[docs]: https://gitlab.com/n-cube/docs/-/blob/master/query_api.md
