use std::collections::{BTreeMap, BTreeSet};

use crate::error::{Error, Result};
use crate::runtime::{Graph, GraphEdge, NodeId, StreamRef};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ChainId(usize);

impl ChainId {
    pub fn as_usize(self) -> usize {
        self.0
    }
}

impl std::fmt::Display for ChainId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "chain_{}", self.0)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EdgeExchange {
    Forward,
    Rebalance,
    KeyBy(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct Chain {
    pub id: ChainId,
    pub parallelism: u16,
    pub nodes: Vec<NodeId>,
}

#[derive(Clone, Debug)]
pub struct ChainEdge {
    pub from: ChainId,
    pub to: ChainId,
    pub stream: StreamRef,
    pub exchange: EdgeExchange,
}

#[derive(Debug, Default)]
pub struct ChainGraph {
    pub chains: Vec<Chain>,
    pub node_to_chain: BTreeMap<NodeId, ChainId>,
    pub edges: Vec<ChainEdge>,
}

impl ChainGraph {
    pub fn from_graph(graph: &Graph) -> Result<Self> {
        ChainGraphBuilder::new(graph).build()
    }

    pub fn display_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        lines.push("chain graph:".to_string());
        for chain in &self.chains {
            let nodes = chain.nodes.iter().map(ToString::to_string).collect::<Vec<_>>().join(" -> ");
            lines.push(format!("  {} (parallelism={}): {}", chain.id, chain.parallelism, nodes));
        }
        for edge in &self.edges {
            lines.push(format!(
                "  edge {} -> {} stream={} exchange={}",
                edge.from,
                edge.to,
                edge.stream,
                edge.exchange.display_name()
            ));
        }
        lines
    }
}

impl EdgeExchange {
    fn display_name(&self) -> String {
        match self {
            EdgeExchange::Forward => "forward".to_string(),
            EdgeExchange::Rebalance => "rebalance".to_string(),
            EdgeExchange::KeyBy(keys) => format!("key_by({})", keys.join(", ")),
        }
    }
}

struct ChainGraphBuilder<'a> {
    graph: &'a Graph,
    chains: Vec<Chain>,
    node_to_chain: BTreeMap<NodeId, ChainId>,
    assigned: BTreeSet<NodeId>,
}

impl<'a> ChainGraphBuilder<'a> {
    fn new(graph: &'a Graph) -> Self {
        Self {
            graph,
            chains: Vec::new(),
            node_to_chain: BTreeMap::new(),
            assigned: BTreeSet::new(),
        }
    }

    fn build(mut self) -> Result<ChainGraph> {
        let root_nodes = self.root_nodes();
        if root_nodes.is_empty() && !self.graph.nodes.is_empty() {
            return Err(Error::message("chain graph has no root nodes; graph may contain a cycle"));
        }

        for node_id in root_nodes {
            if !self.assigned.contains(&node_id) {
                self.build_chain_tree_from(node_id)?;
            }
        }
        self.ensure_all_nodes_assigned()?;

        let edges = self.build_chain_edges()?;
        Ok(ChainGraph {
            chains: self.chains,
            node_to_chain: self.node_to_chain,
            edges,
        })
    }

    fn root_nodes(&self) -> Vec<NodeId> {
        self.graph
            .nodes
            .keys()
            .filter(|node_id| self.incoming_edges(node_id).is_empty())
            .cloned()
            .collect()
    }

    fn build_chain_tree_from(&mut self, start: NodeId) -> Result<()> {
        if self.assigned.contains(&start) {
            return Ok(());
        }

        let tail = self.build_chain_from(start)?;
        let downstream_nodes = self
            .outgoing_edges(&tail)
            .into_iter()
            .map(|edge| edge.to.clone())
            .collect::<Vec<_>>();
        for downstream in downstream_nodes {
            if !self.assigned.contains(&downstream) {
                self.build_chain_tree_from(downstream)?;
            }
        }
        Ok(())
    }

    fn build_chain_from(&mut self, start: NodeId) -> Result<NodeId> {
        let id = ChainId(self.chains.len());
        let start_node = self
            .graph
            .nodes
            .get(&start)
            .ok_or_else(|| Error::message(format!("node '{start}' is not in graph")))?;
        let parallelism = start_node.parallelism;
        let mut nodes = Vec::new();
        let mut current = start;

        loop {
            self.assigned.insert(current.clone());
            self.node_to_chain.insert(current.clone(), id);
            nodes.push(current.clone());

            let Some(next) = self.next_chainable_node(&current) else {
                break;
            };
            if self.assigned.contains(&next) {
                break;
            }
            current = next;
        }

        let tail = nodes
            .last()
            .cloned()
            .ok_or_else(|| Error::message(format!("chain '{id}' has no nodes")))?;
        self.chains.push(Chain { id, parallelism, nodes });
        Ok(tail)
    }

    fn ensure_all_nodes_assigned(&self) -> Result<()> {
        let unassigned = self
            .graph
            .nodes
            .keys()
            .filter(|node_id| !self.assigned.contains(node_id))
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        if unassigned.is_empty() {
            Ok(())
        } else {
            Err(Error::message(format!(
                "chain graph did not assign all nodes from root traversal: {}",
                unassigned.join(", ")
            )))
        }
    }

    fn next_chainable_node(&self, current: &NodeId) -> Option<NodeId> {
        let outgoing = self.outgoing_edges(current);
        if outgoing.len() != 1 {
            return None;
        }

        let next = outgoing[0].to.clone();
        if self.incoming_edges(&next).len() != 1 {
            return None;
        }
        if self.can_chain(current, &next) { Some(next) } else { None }
    }

    fn can_chain(&self, from: &NodeId, to: &NodeId) -> bool {
        let Some(from_node) = self.graph.nodes.get(from) else {
            return false;
        };
        let Some(to_node) = self.graph.nodes.get(to) else {
            return false;
        };
        from_node.parallelism == to_node.parallelism && to_node.key_by.is_empty()
    }

    fn build_chain_edges(&self) -> Result<Vec<ChainEdge>> {
        let mut chain_edges = Vec::new();
        let mut seen = BTreeSet::new();
        for edge in &self.graph.edges {
            let from_chain = *self
                .node_to_chain
                .get(edge.from.node())
                .ok_or_else(|| Error::message(format!("node '{}' has no chain", edge.from.node())))?;
            let to_chain = *self
                .node_to_chain
                .get(&edge.to)
                .ok_or_else(|| Error::message(format!("node '{}' has no chain", edge.to)))?;
            if from_chain == to_chain {
                continue;
            }

            let exchange = self.exchange_for(edge.from.node(), &edge.to)?;
            if seen.insert((from_chain, to_chain, edge.from.clone(), edge.to.clone())) {
                chain_edges.push(ChainEdge {
                    from: from_chain,
                    to: to_chain,
                    stream: edge.from.clone(),
                    exchange,
                });
            }
        }
        Ok(chain_edges)
    }

    fn exchange_for(&self, from: &NodeId, to: &NodeId) -> Result<EdgeExchange> {
        let from_node = self
            .graph
            .nodes
            .get(from)
            .ok_or_else(|| Error::message(format!("node '{from}' is not in graph")))?;
        let to_node = self
            .graph
            .nodes
            .get(to)
            .ok_or_else(|| Error::message(format!("node '{to}' is not in graph")))?;
        if !to_node.key_by.is_empty() {
            Ok(EdgeExchange::KeyBy(to_node.key_by.clone()))
        } else if from_node.parallelism == to_node.parallelism {
            Ok(EdgeExchange::Forward)
        } else {
            Ok(EdgeExchange::Rebalance)
        }
    }

    fn incoming_edges(&self, id: &NodeId) -> Vec<&GraphEdge> {
        self.graph.edges.iter().filter(|edge| &edge.to == id).collect()
    }

    fn outgoing_edges(&self, id: &NodeId) -> Vec<&GraphEdge> {
        self.graph.edges.iter().filter(|edge| edge.from.node() == id).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use crate::runtime::Graph;

    fn parse_config(yaml: &str) -> AppConfig {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn root_traversal_builds_downstream_branch_chains() {
        let config = parse_config(
            r#"
sources:
  csv_file_source:
    type: file
    schema: "id int, name string"
    path: data/example.csv
    format:
      type: csv
transforms:
  route:
    type: router
    inputs: [csv_file_source]
    routes:
      - output: left
      - output: right
sinks:
  left_sink:
    type: print
    inputs: [route.left]
    format:
      type: json
  right_sink:
    type: print
    inputs: [route.right]
    format:
      type: json
active_sinks: [left_sink, right_sink]
"#,
        );
        config.validate().unwrap();
        let graph = Graph::from_config(&config).unwrap();

        let chain_graph = ChainGraph::from_graph(&graph).unwrap();

        assert_eq!(chain_graph.node_to_chain.len(), graph.nodes.len());
        assert_eq!(chain_graph.chains.len(), 3);
        assert!(chain_graph.edges.iter().any(|edge| edge.stream.to_string() == "route.left"));
        assert!(chain_graph.edges.iter().any(|edge| edge.stream.to_string() == "route.right"));
    }

    #[test]
    fn memory_table_upsert_and_query_can_chain_from_config() {
        let config = parse_config(
            r#"
memory_tables:
  users:
    schema: "id int, phone string, name string"
    primary_key: [id]
sources:
  events:
    type: inline
    schema: "user_id int, phone string, name string"
    data:
      - "1,100,Alice"
    format:
      type: csv
transforms:
  update_users:
    type: memory_table_upsert
    inputs: [events]
    upsert:
      table: users
      sql: "select user_id as id, phone, name from tbl"
    output:
      sql: "select * from tbl"
  enrich:
    type: query
    inputs: [update_users]
    sql: "select a.user_id, b.name from tbl a left join users b on a.user_id = b.id"
sinks:
  print_sink:
    type: print
    inputs: [enrich]
    format:
      type: json
active_sinks: [print_sink]
"#,
        );
        config.validate().unwrap();
        let graph = Graph::from_config(&config).unwrap();
        let chain_graph = ChainGraph::from_graph(&graph).unwrap();

        assert_eq!(chain_graph.chains.len(), 1);
        let nodes = chain_graph.chains[0]
            .nodes
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        assert_eq!(nodes, vec!["events", "update_users", "enrich", "print_sink"]);
        assert!(chain_graph.edges.is_empty());
    }
}
