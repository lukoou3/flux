use std::fs;
use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_rolling_file::{RollingConditionBase, RollingFileAppenderBase};
use tracing_subscriber::{EnvFilter, Registry, fmt, layer::SubscriberExt, util::SubscriberInitExt};

use crate::config::LoggingConfig;
use crate::error::{Error, Result};
use crate::utils::size::format_size;

pub struct LoggingGuard {
    _file_guard: WorkerGuard,
}

pub fn setup_logging(config: &LoggingConfig, application_name: &str) -> Result<LoggingGuard> {
    let log_dir = config
        .file
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(log_dir)?;

    let file_appender = RollingFileAppenderBase::new(
        config.file.clone(),
        RollingConditionBase::new().max_size(config.rotation.file_size.as_bytes()),
        config.rotation.backup_count,
    )
    .map_err(|err| Error::message(format!("failed to create rolling log appender: {err}")))?;
    let (file_writer, file_guard) = file_appender.get_non_blocking_appender();

    let filter = EnvFilter::try_new(format!(
        "warn,{}={}",
        env!("CARGO_PKG_NAME").replace('-', "_"),
        config.level.trim().to_ascii_lowercase()
    ))
    .map_err(|err| Error::message(format!("failed to build log filter: {err}")))?;

    let file_layer = fmt::layer()
        .with_writer(file_writer)
        .with_ansi(false)
        .with_target(true)
        .with_thread_names(true)
        .with_thread_ids(true);

    if config.console_enabled {
        let console_layer = fmt::layer()
            .with_writer(std::io::stderr)
            .with_ansi(true)
            .with_target(true)
            .with_thread_names(true)
            .with_thread_ids(true);
        Registry::default()
            .with(filter)
            .with(file_layer)
            .with(console_layer)
            .try_init()
            .map_err(|err| Error::message(format!("failed to initialize logging: {err}")))?;
    } else {
        Registry::default()
            .with(filter)
            .with(file_layer)
            .try_init()
            .map_err(|err| Error::message(format!("failed to initialize logging: {err}")))?;
    }

    tracing::info!(
        application = application_name,
        file = %config.file.display(),
        level = %config.level,
        console_enabled = config.console_enabled,
        rotation_file_size = %format_size(config.rotation.file_size),
        rotation_backup_count = config.rotation.backup_count,
        "logging initialized"
    );

    Ok(LoggingGuard { _file_guard: file_guard })
}
