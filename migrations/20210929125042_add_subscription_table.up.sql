CREATE TABLE subscription (
    subscription_id int PRIMARY KEY GENERATED ALWAYS AS IDENTITY,
    tenant_id int NOT NULL,
    schema_id int NOT NULL,
    query jsonb NOT NULL,
    delivery_type text NOT NULL,
    delivery_parameters jsonb NOT NULL,
    
    created timestamptz NOT NULL DEFAULT NOW()
);

CREATE INDEX subscription_index ON subscription (subscription_id, tenant_id, schema_id);
