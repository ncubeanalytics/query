# Subscription API
Exposes an HTTP API to manage real-time event subscriptions.

Can load config from a TOML file by setting env var `NCUBE_SUBSCRIPTION_API_CONFIG=/path/to/config.toml`

See `src/config.rs` for config fields.


## Endpoints
> All endpoints expect `X-Tenant-Id` header to be set to the id of the tenant making the request.

```
POST /subscriptions
{
    "schema_id": 1,
    "query": { // only filters are allowed in subscription queries for now
        "filters": [
            {
                "field": "field_name",
                "equal": "value"
            }
        ]
    },
    "delivery": {
        "type": "power_bi_push_dataset", // only supported delivery method for now
        "workspace_id": "",
        "dataset_id": "",
        
        // powerbi rest API auth
        "azure_ad_app_tenant_id": "...",
        "azure_ad_app_client_id": "...",
        "azure_ad_app_client_secret": "..."
    }
}
```
Create a new subscription.

```
GET /subscriptions
```
Returns the list of subscriptions for the requesting tenant.


```
GET /subscriptions?delivery_type=type&query={"filters":[{"equal":"val","field":"col"}]}
```
Returns the list of subscriptions for the requesting tenant that match the filters. `delivery_type` is matched exactly,
`query` matches as long as the passed json is contained in the full query of the subscription.

```
DELETE /subscritpions/<subscription_id>
```
Remove a subscription.


[docs]: https://gitlab.com/phaedra-analytics/docs/-/blob/master/push_api.md
