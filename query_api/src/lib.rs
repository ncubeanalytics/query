pub mod config;
pub mod error;
pub mod service;

pub use config::Config;
pub use error::Result;
pub use service::Service;

mod core;
mod http;
mod olap;
mod schema;
mod validate;

#[cfg(test)]
pub mod test_util {
    use std::collections::HashMap;
    use std::iter::FromIterator;

    use crate::schema::{DataType, Field, Revision, Schema};

    /// Just return a schema with id 1.
    pub fn schema_1() -> Schema {
        Schema {
            id: 1,
            tenant_id: 1,
            revisions: HashMap::new(),
            latest_revision: 0,
        }
    }

    impl Schema {
        pub fn with_fields(fields: &[(&str, DataType)]) -> Schema {
            Schema {
                id: 1,
                tenant_id: 1,
                revisions: HashMap::from_iter(vec![(1, Revision::with_fields(fields))].into_iter()),
                latest_revision: 1,
            }
        }
    }

    impl Revision {
        fn with_fields(fields: &[(&str, DataType)]) -> Revision {
            Revision {
                revision: 1,
                fields: fields
                    .iter()
                    .map(|(name, data_type)| (name.to_string(), Field::with((name, *data_type))))
                    .collect(),
            }
        }
    }

    impl Field {
        fn with((name, data_type): (&str, DataType)) -> Field {
            Field {
                name: name.to_owned(),
                data_type,
                required: false,
            }
        }
    }
}
