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
    pub parallelism: usize,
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
        for node_id in self.root_nodes() {
            if !self.assigned.contains(&node_id) {
                self.build_chain_from(node_id)?;
            }
        }
        for node_id in self.graph.nodes.keys() {
            if !self.assigned.contains(node_id) {
                self.build_chain_from(node_id.clone())?;
            }
        }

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

    fn build_chain_from(&mut self, start: NodeId) -> Result<()> {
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

        self.chains.push(Chain { id, parallelism, nodes });
        Ok(())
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
