use std::path::PathBuf;

use crate::config;
use crate::core::parse_schema;
use crate::error::{Error, Result};
use crate::runtime::{ChainGraph, Graph, run_simple};

pub fn run() -> Result<()> {
    let config_path = config_path_from_args().unwrap_or_else(|| PathBuf::from("config/simple_passthrough.yaml"));
    let app_config = config::load_from_path(&config_path)?;
    let graph = Graph::from_config(&app_config)?;
    println!(
        "loaded config: sources={}, lookups={}, transforms={}, sinks={}, active_sinks={}",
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

    maybe_run_simple(&graph)
}

fn maybe_run_simple(graph: &Graph) -> Result<()> {
    if graph.active_sinks.len() != 1 {
        println!(
            "execution skipped: simple runner supports exactly one active sink, got {}",
            graph.active_sinks.len()
        );
        return Ok(());
    }

    match run_simple(graph) {
        Ok(()) => Ok(()),
        Err(Error::Message(message)) if message.contains("runtime is not implemented yet") => {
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
