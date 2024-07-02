-- sequence used to keep track of changes across the subscriptions table
CREATE SEQUENCE subscriptions_change_sequence;

CREATE TABLE subscription (
    subscription_id int PRIMARY KEY GENERATED ALWAYS AS IDENTITY,
    tenant_id int NOT NULL,
    schema_key text NOT NULL,
    query jsonb NOT NULL,
    delivery_type text NOT NULL,
    delivery_parameters jsonb NOT NULL,

    created timestamptz NOT NULL DEFAULT NOW(),
    subscriptions_change bigint NOT NULL DEFAULT nextval('subscriptions_change_sequence'),
    removed timestamptz,
    active boolean NOT NULL DEFAULT TRUE
);

CREATE INDEX subscription_index ON subscription (subscription_id, tenant_id, schema_key);
CREATE INDEX subscriptions_change_index ON subscription (subscriptions_change);
CREATE INDEX subscription_query_contains_index ON subscription USING GIN (query jsonb_path_ops);

CREATE TABLE subscription_progress (
    subscription_id int NOT NULL,
    partition int NOT NULL,
    "offset" bigint NOT NULL,

    -- name the primary key to identify collision errors when UPSERTing
    CONSTRAINT subscription_progress_pk PRIMARY KEY (subscription_id, partition),
    FOREIGN KEY (subscription_id) REFERENCES subscription(subscription_id)
);
