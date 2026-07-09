use std::path::PathBuf;

use crate::config;
use crate::error::Result;

pub fn run() -> Result<()> {
    let config_path =
        config_path_from_args().unwrap_or_else(|| PathBuf::from("config/simple_example.yaml"));
    let app_config = config::load_from_path(&config_path)?;
    println!(
        "loaded config: sources={}, lookups={}, transforms={}, sinks={}, active_sinks={}",
        app_config.sources.len(),
        app_config.lookups.len(),
        app_config.transforms.len(),
        app_config.sinks.len(),
        app_config.active_sink_names().len()
    );
    Ok(())
}

fn config_path_from_args() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-c" | "--config" => return args.next().map(PathBuf::from),
            _ if !arg.starts_with('-') => return Some(PathBuf::from(arg)),
            _ => {}
        }
    }
    None
}
