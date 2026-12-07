//! Logging bootstrap shared by all services. Verbosity is controlled by `RUST_LOG`.

use tracing_subscriber::{EnvFilter, fmt};

pub fn init_telemetry(default_filter: &str) {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_filter));
    fmt().with_env_filter(filter).with_target(false).init();
}
