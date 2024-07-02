pub mod config;
pub mod error;
pub mod service;

pub use config::Config;
pub use error::Result;
pub use service::Service;

mod core;
mod http;
mod storage;
mod validate;

pub const PKG_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PKG_NAME: &str = env!("CARGO_PKG_NAME");
