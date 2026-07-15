use std::path::PathBuf;

use crate::config;
use crate::core::parse_schema;
use crate::error::{Error, Result};
use crate::logging::setup_logging;
use crate::runtime::{ChainGraph, Graph, ShutdownController, run_chained};

pub fn run() -> Result<()> {
    let config_path = config_path_from_args().unwrap_or_else(|| PathBuf::from("config/simple_passthrough.yaml"));
    let app_config = config::load_from_path(&config_path)?;
    let _logging_guard = setup_logging(&app_config.logging, &app_config.application.name)?;
    let shutdown = ShutdownController::new();
    install_shutdown_handler(shutdown.clone())?;
    let graph = Graph::from_config(&app_config)?;
    tracing::info!(
        config = %config_path.display(),
        application = %app_config.application.name,
        parallelism = app_config.application.parallelism,
        channel_capacity = app_config.application.channel_capacity,
        "loaded config"
    );
    println!(
        "loaded config: application={}, parallelism={}, channel_capacity={}, sources={}, lookups={}, transforms={}, sinks={}, active_sinks={}",
        app_config.application.name,
        app_config.application.parallelism,
        app_config.application.channel_capacity,
        app_config.sources.len(),
        app_config.lookups.len(),
        app_config.transforms.len(),
        app_config.sinks.len(),
        app_config.active_sink_names().len()
    );
    for (name, source) in &app_config.sources {
        let schema = parse_schema(&source.schema)?;
        println!("source schema {name}: {schema}");
    }
    for line in graph.display_lines() {
        println!("{line}");
    }
    let chain_graph = ChainGraph::from_graph(&graph)?;
    for line in chain_graph.display_lines() {
        println!("{line}");
    }

    run_chained(&graph, &chain_graph, shutdown)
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

fn install_shutdown_handler(shutdown: ShutdownController) -> Result<()> {
    ctrlc::set_handler(move || {
        if shutdown.request_shutdown() {
            tracing::info!("shutdown signal received, stopping gracefully");
            eprintln!("shutdown signal received, stopping gracefully...");
        }
    })
    .map_err(|err| Error::message(format!("failed to install shutdown signal handler: {err}")))
}
