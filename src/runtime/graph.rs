use std::collections::{BTreeMap, BTreeSet};

use crate::config::{AppConfig, ApplicationConfig, BuildContext, InputSchema, union_input_schema};
use crate::connector::MemoryTableLookupProvider;
use crate::core::{Schema, parse_schema};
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

#[derive(Debug)]
pub enum ProviderNode {
    Source(Box<dyn crate::config::SourceProvider>),
    Transform(Box<dyn crate::config::TransformProvider>),
    Sink(Box<dyn crate::config::SinkProvider>),
}

impl ProviderNode {
    pub fn kind(&self) -> NodeKind {
        match self {
            ProviderNode::Source(_) => NodeKind::Source,
            ProviderNode::Transform(_) => NodeKind::Transform,
            ProviderNode::Sink(_) => NodeKind::Sink,
        }
    }

    pub fn output_schema(&self, output: Option<&str>) -> Option<&Schema> {
        match self {
            ProviderNode::Source(provider) => {
                if output.is_none() {
                    Some(provider.schema())
                } else {
                    None
                }
            }
            ProviderNode::Transform(provider) => provider.output_schema(output),
            ProviderNode::Sink(_) => None,
        }
    }

    pub fn as_source(&self) -> Option<&dyn crate::config::SourceProvider> {
        match self {
            ProviderNode::Source(provider) => Some(provider.as_ref()),
            _ => None,
        }
    }

    pub fn as_transform(&self) -> Option<&dyn crate::config::TransformProvider> {
        match self {
            ProviderNode::Transform(provider) => Some(provider.as_ref()),
            _ => None,
        }
    }

    pub fn as_sink(&self) -> Option<&dyn crate::config::SinkProvider> {
        match self {
            ProviderNode::Sink(provider) => Some(provider.as_ref()),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct GraphNode {
    pub id: NodeId,
    pub parallelism: u16,
    pub key_by: Vec<String>,
    pub provider: ProviderNode,
}

impl GraphNode {
    pub fn kind(&self) -> NodeKind {
        self.provider.kind()
    }
}

#[derive(Clone, Debug)]
pub struct GraphEdge {
    pub from: StreamRef,
    pub to: NodeId,
}

#[derive(Debug, Default)]
pub struct Graph {
    pub application: ApplicationConfig,
    pub build_context: BuildContext,
    pub nodes: BTreeMap<NodeId, GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub active_sinks: Vec<NodeId>,
}

impl Graph {
    pub fn from_config(config: &AppConfig) -> Result<Self> {
        let mut builder = GraphBuilder::new(config);
        builder.build()
    }

    pub fn node(&self, id: &str) -> Option<&GraphNode> {
        self.nodes.get(&NodeId::new(id))
    }

    pub fn display_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        lines.push("runtime graph:".to_string());
        for node in self.nodes.values() {
            let key_by = if node.key_by.is_empty() {
                String::new()
            } else {
                format!(", key_by=[{}]", node.key_by.join(", "))
            };
            lines.push(format!("  {:?}: {} (parallelism={}{})", node.kind(), node.id, node.parallelism, key_by));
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
}

impl<'a> GraphBuilder<'a> {
    fn new(config: &'a AppConfig) -> Self {
        Self {
            config,
            graph: Graph {
                application: config.application.clone(),
                ..Graph::default()
            },
            visiting: BTreeSet::new(),
        }
    }

    fn build(&mut self) -> Result<Graph> {
        self.build_memory_tables()?;
        self.build_lookups()?;
        for sink_name in self.config.active_sink_names() {
            let sink_id = NodeId::new(sink_name.clone());
            self.graph.active_sinks.push(sink_id.clone());
            self.build_sink(&sink_id)?;
        }
        Ok(std::mem::take(&mut self.graph))
    }

    fn build_memory_tables(&mut self) -> Result<()> {
        for (name, table) in &self.config.memory_tables {
            let schema = parse_schema(&table.schema)?;
            let primary_key = field_indexes("memory table primary_key", name, &schema, &table.primary_key)?;
            let table_ref = self
                .graph
                .build_context
                .memory_tables
                .register_table(name.clone(), schema.clone(), primary_key)?;
            self.graph
                .build_context
                .session
                .register_lookup(name.clone(), schema.clone())?;
            self.graph
                .build_context
                .lookups
                .insert(name.clone(), Box::new(MemoryTableLookupProvider::new(name.clone(), schema, table_ref)));
        }
        Ok(())
    }

    fn build_lookups(&mut self) -> Result<()> {
        for (name, lookup) in &self.config.lookups {
            let schema = parse_schema(&lookup.schema)?;
            self.graph
                .build_context
                .session
                .register_lookup(name.clone(), schema.clone())?;
            let provider = lookup.inner.build(name, schema)?;
            self.graph.build_context.lookups.insert(name.clone(), provider);
        }
        Ok(())
    }

    fn build_sink(&mut self, sink_id: &NodeId) -> Result<()> {
        if self.graph.nodes.contains_key(sink_id) {
            return Ok(());
        }
        self.enter(sink_id)?;
        let sink = self
            .config
            .sinks
            .get(sink_id.as_str())
            .ok_or_else(|| Error::message(format!("sink '{sink_id}' is not defined")))?;
        let (input_schemas, input_edges) = self.build_input_streams(&sink.inputs)?;
        let input_schema = union_input_schema("sink", sink_id.as_str(), &input_schemas)?;

        let provider = sink.inner.build(sink_id.as_str(), input_schema, &self.graph.build_context)?;
        self.add_node(GraphNode {
            id: sink_id.clone(),
            parallelism: sink.parallelism.unwrap_or(self.config.application.parallelism),
            key_by: Vec::new(),
            provider: ProviderNode::Sink(provider),
        });
        for input in input_edges {
            self.add_edge(input, sink_id.clone());
        }
        self.leave(sink_id);
        Ok(())
    }

    fn build_source(&mut self, source_id: &NodeId) -> Result<()> {
        if self.graph.nodes.contains_key(source_id) {
            return Ok(());
        }
        let source = self
            .config
            .sources
            .get(source_id.as_str())
            .ok_or_else(|| Error::message(format!("source '{source_id}' is not defined")))?;
        let schema = parse_schema(&source.schema)?;
        let provider = source.inner.build(source_id.as_str(), schema)?;
        self.add_node(GraphNode {
            id: source_id.clone(),
            parallelism: self.config.application.parallelism,
            key_by: Vec::new(),
            provider: ProviderNode::Source(provider),
        });
        Ok(())
    }

    fn build_transform(&mut self, transform_id: &NodeId) -> Result<()> {
        if self.graph.nodes.contains_key(transform_id) {
            return Ok(());
        }
        self.enter(transform_id)?;
        let transform = self
            .config
            .transforms
            .get(transform_id.as_str())
            .ok_or_else(|| Error::message(format!("transform '{transform_id}' is not defined")))?;

        let (input_schemas, input_edges) = self.build_input_streams(&transform.inputs)?;

        let provider = transform
            .inner
            .build(transform_id.as_str(), input_schemas, &self.graph.build_context)?;
        self.add_node(GraphNode {
            id: transform_id.clone(),
            parallelism: transform.parallelism.unwrap_or(self.config.application.parallelism),
            key_by: transform.key_by.clone(),
            provider: ProviderNode::Transform(provider),
        });
        for input in input_edges {
            self.add_edge(input, transform_id.clone());
        }
        self.leave(transform_id);
        Ok(())
    }

    fn build_stream(&mut self, stream: &StreamRef) -> Result<Schema> {
        let node_id = stream.node();
        if self.config.sources.contains_key(node_id.as_str()) {
            if stream.output().is_some() {
                return Err(Error::message(format!("source stream '{stream}' must not specify an output")));
            }
            self.build_source(node_id)?;
        } else if self.config.transforms.contains_key(node_id.as_str()) {
            self.build_transform(node_id)?;
        } else {
            return Err(Error::message(format!(
                "stream '{stream}' references unknown source or transform '{}'",
                node_id
            )));
        }

        let node = self
            .graph
            .nodes
            .get(node_id)
            .ok_or_else(|| Error::message(format!("node '{node_id}' was not built")))?;
        node.provider
            .output_schema(stream.output())
            .cloned()
            .ok_or_else(|| Error::message(format!("stream '{stream}' has no output schema on node '{}'", node_id)))
    }

    fn build_input_streams(&mut self, inputs: &[String]) -> Result<(Vec<InputSchema>, Vec<StreamRef>)> {
        let mut input_schemas = Vec::with_capacity(inputs.len());
        let mut input_edges = Vec::with_capacity(inputs.len());

        for input in inputs {
            let stream = StreamRef::parse(input);
            let schema = self.build_stream(&stream)?;
            input_schemas.push(InputSchema {
                input: stream.to_string(),
                schema,
            });
            input_edges.push(stream);
        }

        Ok((input_schemas, input_edges))
    }

    fn add_node(&mut self, node: GraphNode) {
        self.graph.nodes.entry(node.id.clone()).or_insert(node);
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
        if !self.visiting.insert(id.clone()) {
            return Err(Error::message(format!("cycle detected at node '{id}'")));
        }
        Ok(())
    }

    fn leave(&mut self, id: &NodeId) {
        self.visiting.remove(id);
    }
}

fn field_indexes(kind: &str, owner: &str, schema: &Schema, fields: &[String]) -> Result<Vec<usize>> {
    if fields.is_empty() {
        return Err(Error::message(format!("{kind} for '{owner}' must not be empty")));
    }
    fields
        .iter()
        .map(|field| {
            schema
                .index_of(field)
                .ok_or_else(|| Error::message(format!("{kind} for '{owner}' references unknown field '{field}'")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::{ChainGraph, EdgeExchange};

    fn parse_config(yaml: &str) -> AppConfig {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn sink_parallelism_can_override_application_default() {
        let config = parse_config(
            r#"
application:
  parallelism: 1
sources:
  csv_file_source:
    type: file
    schema: "id int"
    path: data/example.csv
    format:
      type: csv
sinks:
  print_sink:
    type: print
    inputs: [csv_file_source]
    parallelism: 2
    format:
      type: json
active_sinks: [print_sink]
"#,
        );
        config.validate().unwrap();

        let graph = Graph::from_config(&config).unwrap();
        let sink = graph.node("print_sink").unwrap();
        assert_eq!(sink.parallelism, 2);

        let chain_graph = ChainGraph::from_graph(&graph).unwrap();
        assert_eq!(chain_graph.chains.len(), 2);
        assert!(matches!(chain_graph.edges[0].exchange, EdgeExchange::Rebalance));
    }

    #[test]
    fn graph_rejects_sink_inputs_with_different_schemas() {
        let config = parse_config(
            r#"
sources:
  left_source:
    type: file
    schema: "id int"
    path: data/left.csv
    format:
      type: csv
  right_source:
    type: file
    schema: "id int, name string"
    path: data/right.csv
    format:
      type: csv
transforms:
sinks:
  print_sink:
    type: print
    inputs: [left_source, right_source]
    format:
      type: json
active_sinks: [print_sink]
"#,
        );
        config.validate().unwrap();

        let err = Graph::from_config(&config).unwrap_err();
        assert!(err.to_string().contains("expects all input schemas to be equal"));
    }

    #[test]
    fn union_transform_rejects_inputs_with_different_schemas() {
        let config = parse_config(
            r#"
sources:
  left_source:
    type: file
    schema: "id int"
    path: data/left.csv
    format:
      type: csv
  right_source:
    type: file
    schema: "id int, name string"
    path: data/right.csv
    format:
      type: csv
transforms:
  unioned:
    type: union
    inputs: [left_source, right_source]
sinks:
  print_sink:
    type: print
    inputs: [unioned]
    format:
      type: json
active_sinks: [print_sink]
"#,
        );
        config.validate().unwrap();

        let err = Graph::from_config(&config).unwrap_err();
        assert!(
            err.to_string()
                .contains("union transform 'unioned' expects all input schemas to be equal")
        );
    }

    #[test]
    fn graph_builds_lookup_context() {
        let config = parse_config(
            r#"
sources:
  csv_file_source:
    type: file
    schema: "id int, cate_id int"
    path: data/example.csv
    format:
      type: csv
lookups:
  category_lookup:
    type: file
    schema: "cate_id int, cate_name string"
    path: data/category.json
    format:
      type: json
sinks:
  print_sink:
    type: print
    inputs: [csv_file_source]
    format:
      type: json
active_sinks: [print_sink]
"#,
        );
        config.validate().unwrap();

        let graph = Graph::from_config(&config).unwrap();

        assert!(graph.build_context.lookups.contains_key("category_lookup"));
        assert_eq!(
            graph
                .build_context
                .lookups
                .get("category_lookup")
                .unwrap()
                .schema()
                .to_string(),
            "cate_id int, cate_name string"
        );
        assert!(matches!(
            graph.build_context.session.resolve_relation("category_lookup").unwrap(),
            crate::core::logical_plan::LogicalPlan::LookupRelation(_)
        ));
    }
}
