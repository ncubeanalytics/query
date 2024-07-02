# Subscription API
Exposes an HTTP API to manage real-time query subscriptions.

## Endpoints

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


[docs]: https://gitlab.com/n-cube/docs/-/blob/master/push_api.md
