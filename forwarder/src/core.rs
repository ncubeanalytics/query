pub struct Core;

// PLACEHOLDERS
pub struct SubscriptionUpdates;
pub struct KafkaEventConsumer;
pub struct KafkaEventProducer;
pub struct Sub;
pub struct Msg;
pub struct EventDeliverer;

impl Core {
    pub fn run(
        // to receive new and deleted subscription updates
        subscriptions: SubscriptionUpdates,
        // to subscribe to and receive schema events; includes historic DW
        events: EventDeliverer,
        // filtered event producer
        event_producer: KafkaEventProducer,
    ) {
    }

    fn handle_new_sub(sub: Sub) {
        // 1. run historic query and push every row as a separate message to the right kafka topic
        //    based on subscription delivery type
        // 2. start a buffer to keep all incoming messages for schema on the already subscribed
        //    consumer
        // 3. create a different consumer to reconsume all messages from last offset in each
        //    partition from historic query up to buffer start
        // 4. send all buffered messages
    }

    fn handle_removed_sub(sub: Sub) {
        // 1. stop filtering and sending events
        // 2. if this was the only remaining subscription for a schema, stop consuming the schema
        //    topic
    }

    fn handle_message(msg: Msg) {
        // 1. for each subscription of the message schema:
        //      * if message matches query send it, partitioned by subscription id (using kafka
        //      message key); attach schema event topic partition and offset
        //      * update subscription progress in db (maybe batched)
        // 2. after each subscription is matched and sent commit the consumer offset
    }
}
