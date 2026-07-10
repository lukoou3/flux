use crate::config::AppConfig;
use crate::connector::Source;
use crate::core::{Schema, parse_schema};
use crate::error::{Error, Result};

pub fn run_simple(config: &AppConfig) -> Result<()> {
    let active_sinks = config.active_sink_names();
    if active_sinks.len() != 1 {
        return Err(Error::message(format!(
            "simple runner supports exactly one active sink, got {}",
            active_sinks.len()
        )));
    }

    let sink_name = active_sinks[0];
    let sink_config = config
        .sinks
        .get(sink_name)
        .ok_or_else(|| Error::message(format!("sink '{sink_name}' is not defined")))?;
    if sink_config.inputs.len() != 1 {
        return Err(Error::message(format!("simple runner supports exactly one sink input for '{sink_name}'")));
    }

    let sink_input = sink_config.inputs[0].as_str();
    if config.sources.contains_key(sink_input) {
        let source_schema = source_schema(config, sink_input)?;
        let mut source = build_source(config, sink_input)?;
        let mut sink = sink_config
            .inner
            .build(sink_name, sink_config, source_schema)?
            .create_sink()?;
        source.open()?;
        sink.open()?;
        while let Some(row) = source.poll_next()? {
            sink.invoke(row.as_ref())?;
        }
        sink.close()?;
        source.close()?;
        return Ok(());
    }

    let transform_name = sink_input.split_once('.').map(|(name, _)| name).unwrap_or(sink_input);
    let transform_config = config
        .transforms
        .get(transform_name)
        .ok_or_else(|| Error::message(format!("simple runner cannot resolve sink input '{sink_input}'")))?;
    if transform_config.inputs.len() != 1 {
        return Err(Error::message(format!(
            "simple runner supports exactly one input for transform '{transform_name}'"
        )));
    }

    let source_name = transform_config.inputs[0].as_str();
    let source_schema = source_schema(config, source_name)?;
    let mut source = build_source(config, source_name)?;
    let mut transform = transform_config
        .inner
        .build(transform_name, transform_config)?
        .create_transform()?;
    let mut sink = sink_config
        .inner
        .build(sink_name, sink_config, source_schema)?
        .create_sink()?;

    source.open()?;
    transform.open()?;
    sink.open()?;
    while let Some(row) = source.poll_next()? {
        let row = transform.process(row)?;
        sink.invoke(row.as_ref())?;
    }
    sink.close()?;
    transform.close()?;
    source.close()?;
    Ok(())
}

fn source_schema(config: &AppConfig, source_name: &str) -> Result<Schema> {
    let source_config = config
        .sources
        .get(source_name)
        .ok_or_else(|| Error::message(format!("source '{source_name}' is not defined")))?;
    parse_schema(&source_config.schema)
}

fn build_source(config: &AppConfig, source_name: &str) -> Result<Box<dyn Source>> {
    let source_config = config
        .sources
        .get(source_name)
        .ok_or_else(|| Error::message(format!("source '{source_name}' is not defined")))?;
    source_config.inner.build(source_name, source_config)?.create_source()
}
