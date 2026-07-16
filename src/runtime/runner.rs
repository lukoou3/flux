use crate::connector::SourcePollResult;
use crate::error::{Error, Result};
use crate::runtime::{Graph, NodeKind};
use crate::transform::Collector;

const SIMPLE_IDLE_SLEEP: std::time::Duration = std::time::Duration::from_millis(10);

pub fn run_simple(graph: &Graph) -> Result<()> {
    if graph.active_sinks.len() != 1 {
        return Err(Error::message(format!(
            "simple runner supports exactly one active sink, got {}",
            graph.active_sinks.len()
        )));
    }

    let sink_id = &graph.active_sinks[0];
    let sink_node = graph
        .nodes
        .get(sink_id)
        .ok_or_else(|| Error::message(format!("sink '{sink_id}' is not in graph")))?;
    let sink_provider = sink_node
        .provider
        .as_sink()
        .ok_or_else(|| Error::message(format!("node '{sink_id}' is not a sink")))?;
    let mut sink = sink_provider.create_sink()?;

    let sink_edges: Vec<_> = graph.edges.iter().filter(|edge| &edge.to == sink_id).collect();
    if sink_edges.len() != 1 {
        return Err(Error::message(format!(
            "simple runner supports exactly one input edge for sink '{sink_id}'"
        )));
    }

    let input_stream = &sink_edges[0].from;
    let upstream = graph
        .nodes
        .get(input_stream.node())
        .ok_or_else(|| Error::message(format!("upstream node '{}' is not in graph", input_stream.node())))?;

    match upstream.kind() {
        NodeKind::Source => {
            let mut source = upstream
                .provider
                .as_source()
                .ok_or_else(|| Error::message("upstream node is not a source"))?
                .create_source()?;
            source.open()?;
            sink.open()?;
            loop {
                match source.poll_next()? {
                    SourcePollResult::Data(row) => {
                        if let Err(err) = sink.invoke(row.as_ref()) {
                            tracing::warn!(error = %err, "simple runner skipped one record after sink error");
                        }
                    }
                    SourcePollResult::Idle => std::thread::sleep(SIMPLE_IDLE_SLEEP),
                    SourcePollResult::End => break,
                }
            }
            sink.close()?;
            source.close()?;
        }
        NodeKind::Transform => {
            let transform_edges: Vec<_> = graph.edges.iter().filter(|edge| edge.to == upstream.id).collect();
            if transform_edges.len() != 1 {
                return Err(Error::message(format!(
                    "simple runner supports exactly one input edge for transform '{}'",
                    upstream.id
                )));
            }
            let source_stream = &transform_edges[0].from;
            let source_node = graph
                .nodes
                .get(source_stream.node())
                .ok_or_else(|| Error::message(format!("source node '{}' is not in graph", source_stream.node())))?;
            let mut source = source_node
                .provider
                .as_source()
                .ok_or_else(|| Error::message(format!("node '{}' is not a source", source_node.id)))?
                .create_source()?;
            let mut transform = upstream
                .provider
                .as_transform()
                .ok_or_else(|| Error::message(format!("node '{}' is not a transform", upstream.id)))?
                .create_transform()?;

            source.open()?;
            transform.open()?;
            sink.open()?;
            loop {
                match source.poll_next()? {
                    SourcePollResult::Data(row) => {
                        let mut collector = SingleRowCollector::default();
                        if let Err(err) = transform.process(crate::core::RowView::shared(row), &mut collector) {
                            tracing::warn!(error = %err, "simple runner skipped one record after transform error");
                            continue;
                        }
                        if let Some(row) = collector.row
                            && let Err(err) = sink.invoke(row.as_ref())
                        {
                            tracing::warn!(error = %err, "simple runner skipped one record after sink error");
                        }
                    }
                    SourcePollResult::Idle => std::thread::sleep(SIMPLE_IDLE_SLEEP),
                    SourcePollResult::End => break,
                }
            }
            sink.close()?;
            transform.close()?;
            source.close()?;
        }
        NodeKind::Sink => {
            return Err(Error::message("sink cannot be upstream of sink in simple runner"));
        }
    }

    Ok(())
}

#[derive(Default)]
struct SingleRowCollector {
    row: Option<crate::core::RowRef>,
}

impl Collector for SingleRowCollector {
    fn collect(&mut self, output: Option<&str>, row: crate::core::RowView<'_>) -> Result<()> {
        if output.is_some() {
            return Err(Error::message("simple runner only supports default transform output"));
        }
        if self.row.replace(row.into_row_ref()).is_some() {
            return Err(Error::message("simple runner only supports one output row per input row"));
        }
        Ok(())
    }
}
