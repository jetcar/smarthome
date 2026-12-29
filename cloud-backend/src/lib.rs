//! Standalone Cloud SmartHome microservice extracted from Passi.

pub mod admin_cookie;
pub mod bff;
pub mod http;
pub mod http_format;
pub mod http_smarthome;
pub mod http_static;
pub mod news_context;
pub mod observability;
pub mod os_rng;
pub mod pg_pool;
pub mod signing_keys;
pub mod smarthome_schedules;
pub mod telemetry_shipper;
pub mod transport_tls;

pub use bff::{SmartHomeBffState, with_smarthome_bff};
pub use http_smarthome::{SmartHomeState, with_smarthome};
