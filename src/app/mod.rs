use std::path::PathBuf;

use crate::config;
use crate::core::parse_schema;
use crate::error::{Error, Result};
use crate::logging::setup_logging;
use crate::runtime::{ChainGraph, Graph, run_chained};

pub fn run() -> Result<()> {
    let config_path = config_path_from_args().unwrap_or_else(|| PathBuf::from("config/simple_passthrough.yaml"));
    let app_config = config::load_from_path(&config_path)?;
    let _logging_guard = setup_logging(&app_config.logging, &app_config.application.name)?;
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

    maybe_run_chained(&graph)
}

fn maybe_run_chained(graph: &Graph) -> Result<()> {
    match run_chained(graph) {
        Ok(()) => Ok(()),
        Err(Error::Message(message)) if message.contains("runtime is not implemented yet") => {
            println!("execution skipped: {message}");
            Ok(())
        }
        Err(Error::Message(message)) if message.contains("chain runner currently") => {
            println!("execution skipped: {message}");
            Ok(())
        }
        Err(err) => Err(err),
    }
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
