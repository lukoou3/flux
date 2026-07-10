use std::collections::{BTreeMap, BTreeSet};

use crate::config::AppConfig;
use crate::error::{Error, Result};

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct NodeId(String);

impl NodeId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for NodeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct StreamRef {
    node: NodeId,
    output: Option<String>,
}

impl StreamRef {
    pub fn parse(value: &str) -> Self {
        match value.split_once('.') {
            Some((node, output)) => Self {
                node: NodeId::new(node),
                output: Some(output.to_string()),
            },
            None => Self {
                node: NodeId::new(value),
                output: None,
            },
        }
    }

    pub fn node(&self) -> &NodeId {
        &self.node
    }

    pub fn output(&self) -> Option<&str> {
        self.output.as_deref()
    }
}

impl std::fmt::Display for StreamRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.output {
            Some(output) => write!(f, "{}.{}", self.node, output),
            None => write!(f, "{}", self.node),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NodeKind {
    Source,
    Transform,
    Sink,
}

#[derive(Clone, Debug)]
pub struct GraphNode {
    pub id: NodeId,
    pub kind: NodeKind,
}

#[derive(Clone, Debug)]
pub struct GraphEdge {
    pub from: StreamRef,
    pub to: NodeId,
}

#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub nodes: BTreeMap<NodeId, GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub active_sinks: Vec<NodeId>,
}

impl Graph {
    pub fn from_config(config: &AppConfig) -> Result<Self> {
        let mut builder = GraphBuilder::new(config);
        builder.build()
    }

    pub fn display_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        lines.push("runtime graph:".to_string());
        for node in self.nodes.values() {
            lines.push(format!("  {:?}: {}", node.kind, node.id));
            for edge in self.edges.iter().filter(|edge| edge.to == node.id) {
                lines.push(format!("    input <- {}", edge.from));
            }
            for edge in self.edges.iter().filter(|edge| edge.from.node() == &node.id) {
                lines.push(format!("    output {} -> {}", edge.from, edge.to));
            }
        }
        lines
    }
}

struct GraphBuilder<'a> {
    config: &'a AppConfig,
    graph: Graph,
    visiting: BTreeSet<NodeId>,
    visited: BTreeSet<NodeId>,
}

impl<'a> GraphBuilder<'a> {
    fn new(config: &'a AppConfig) -> Self {
        Self {
            config,
            graph: Graph::default(),
            visiting: BTreeSet::new(),
            visited: BTreeSet::new(),
        }
    }

    fn build(&mut self) -> Result<Graph> {
        for sink_name in self.config.active_sink_names() {
            let sink_id = NodeId::new(sink_name.clone());
            self.graph.active_sinks.push(sink_id.clone());
            self.visit_sink(&sink_id)?;
        }
        Ok(std::mem::take(&mut self.graph))
    }

    fn visit_sink(&mut self, sink_id: &NodeId) -> Result<()> {
        let sink = self
            .config
            .sinks
            .get(sink_id.as_str())
            .ok_or_else(|| Error::message(format!("sink '{sink_id}' is not defined")))?;

        self.enter(sink_id)?;
        self.add_node(sink_id.clone(), NodeKind::Sink);
        for input in &sink.inputs {
            let stream = StreamRef::parse(input);
            self.visit_stream(&stream)?;
            self.add_edge(stream, sink_id.clone());
        }
        self.leave(sink_id);
        Ok(())
    }

    fn visit_transform(&mut self, transform_id: &NodeId) -> Result<()> {
        if self.visited.contains(transform_id) {
            return Ok(());
        }

        let transform = self
            .config
            .transforms
            .get(transform_id.as_str())
            .ok_or_else(|| Error::message(format!("transform '{transform_id}' is not defined")))?;

        self.enter(transform_id)?;
        self.add_node(transform_id.clone(), NodeKind::Transform);
        for input in &transform.inputs {
            let stream = StreamRef::parse(input);
            self.visit_stream(&stream)?;
            self.add_edge(stream, transform_id.clone());
        }
        self.leave(transform_id);
        Ok(())
    }

    fn visit_stream(&mut self, stream: &StreamRef) -> Result<()> {
        let node_id = stream.node();
        if self.config.sources.contains_key(node_id.as_str()) {
            if stream.output().is_some() {
                return Err(Error::message(format!("source stream '{stream}' must not specify an output")));
            }
            self.add_node(node_id.clone(), NodeKind::Source);
            return Ok(());
        }
        if let Some(transform) = self.config.transforms.get(node_id.as_str()) {
            if let (Some(output), Some(outputs)) = (stream.output(), transform.inner.output_names()) {
                if !outputs.iter().any(|candidate| candidate == output) {
                    return Err(Error::message(format!(
                        "stream '{stream}' references unknown output '{output}' on transform '{}'",
                        node_id
                    )));
                }
            }
            return self.visit_transform(node_id);
        }
        Err(Error::message(format!(
            "stream '{stream}' references unknown source or transform '{}'",
            node_id
        )))
    }

    fn add_node(&mut self, id: NodeId, kind: NodeKind) {
        self.graph.nodes.entry(id.clone()).or_insert(GraphNode { id, kind });
    }

    fn add_edge(&mut self, from: StreamRef, to: NodeId) {
        let edge = GraphEdge { from, to };
        if !self
            .graph
            .edges
            .iter()
            .any(|existing| existing.from == edge.from && existing.to == edge.to)
        {
            self.graph.edges.push(edge);
        }
    }

    fn enter(&mut self, id: &NodeId) -> Result<()> {
        if self.visited.contains(id) {
            return Ok(());
        }
        if !self.visiting.insert(id.clone()) {
            return Err(Error::message(format!("cycle detected at node '{id}'")));
        }
        Ok(())
    }

    fn leave(&mut self, id: &NodeId) {
        self.visiting.remove(id);
        self.visited.insert(id.clone());
    }
}
