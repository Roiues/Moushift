use env_logger::Env;

/// Initialize process-wide logging.
///
/// Logs go to stderr (visible in the terminal running `tauri dev`). The level
/// is controlled by `RUST_LOG` and defaults to `info`. Only metadata is
/// logged — never file contents.
pub fn init() {
    env_logger::Builder::from_env(Env::default().default_filter_or("info"))
        .format_timestamp(Some(env_logger::fmt::TimestampPrecision::Millis))
        .init();
}
