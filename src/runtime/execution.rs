use std::collections::BTreeMap;

use crossbeam_channel::{Receiver, bounded};

use crate::config::{SinkProvider, SourceProvider, TransformProvider};
use crate::connector::{Sink, Source};
use crate::error::{Error, Result};
use crate::runtime::{Chain, ChainGraph, ChainId, Exchange, ExchangeSet, Graph, Partitioner, ProviderNode, StreamRecord};
use crate::transform::Transform;

pub(crate) enum RuntimeOperator {
    Source(Box<dyn Source>),
    Transform(Box<dyn Transform>),
    Sink(Box<dyn Sink>),
}

pub(crate) enum RuntimeOperatorSpec {
    Source(Box<dyn SourceProvider>),
    Transform(Box<dyn TransformProvider>),
    Sink(Box<dyn SinkProvider>),
}

pub struct ExecutionGraph {
    pub(crate) tasks: Vec<ExecutionTask>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) struct TaskId {
    pub chain_id: ChainId,
    pub subtask_index: usize,
}

impl TaskId {
    fn new(chain_id: ChainId, subtask_index: usize) -> Self {
        Self { chain_id, subtask_index }
    }
}

pub(crate) struct ExecutionTask {
    pub name: String,
    pub operator_specs: Vec<RuntimeOperatorSpec>,
    pub inputs: Vec<Receiver<StreamRecord>>,
    pub exchanges: ExchangeSet,
}

impl ExecutionGraph {
    pub fn from_graph(graph: &Graph) -> Result<Self> {
        let chain_graph = ChainGraph::from_graph(graph)?;
        Self::from_chain_graph(graph, &chain_graph)
    }

    pub fn from_chain_graph(graph: &Graph, chain_graph: &ChainGraph) -> Result<Self> {
        validate_chain_graph(chain_graph)?;
        let mut channels = RuntimeChannels::new(chain_graph, graph.application.channel_capacity)?;
        let task_count = chain_graph.chains.iter().map(|chain| chain.parallelism).sum();
        let mut tasks = Vec::with_capacity(task_count);

        for chain in &chain_graph.chains {
            for subtask_index in 0..chain.parallelism {
                let id = TaskId::new(chain.id, subtask_index);
                tasks.push(ExecutionTask {
                    name: task_name(chain, subtask_index),
                    operator_specs: build_chain_operator_specs(graph, chain)?,
                    inputs: channels.take_inputs(id),
                    exchanges: channels.take_exchanges(id),
                });
            }
        }

        Ok(Self { tasks })
    }

    pub(crate) fn into_tasks(self) -> Vec<ExecutionTask> {
        self.tasks
    }
}

fn validate_chain_graph(chain_graph: &ChainGraph) -> Result<()> {
    for chain in &chain_graph.chains {
        if chain.parallelism == 0 {
            return Err(Error::message(format!("chain '{}' must have parallelism greater than 0", chain.id)));
        }
    }
    Ok(())
}

fn task_name(chain: &Chain, subtask_index: usize) -> String {
    let prefix = chain.nodes.iter().map(|node| node.as_str()).collect::<Vec<_>>().join("-");
    format!("{prefix}-{subtask_index}")
}

fn build_chain_operator_specs(graph: &Graph, chain: &Chain) -> Result<Vec<RuntimeOperatorSpec>> {
    let mut operators = Vec::with_capacity(chain.nodes.len());
    for node_id in &chain.nodes {
        let node = graph
            .nodes
            .get(node_id)
            .ok_or_else(|| Error::message(format!("node '{node_id}' is not in graph")))?;
        match &node.provider {
            ProviderNode::Source(provider) => {
                operators.push(RuntimeOperatorSpec::Source(provider.clone()));
            }
            ProviderNode::Transform(provider) => {
                operators.push(RuntimeOperatorSpec::Transform(provider.clone()));
            }
            ProviderNode::Sink(provider) => {
                operators.push(RuntimeOperatorSpec::Sink(provider.clone()));
            }
        }
    }
    Ok(operators)
}

pub(crate) fn create_runtime_operators(specs: Vec<RuntimeOperatorSpec>) -> Result<Vec<RuntimeOperator>> {
    specs
        .into_iter()
        .map(|spec| match spec {
            RuntimeOperatorSpec::Source(provider) => provider.create_source().map(RuntimeOperator::Source),
            RuntimeOperatorSpec::Transform(provider) => provider.create_transform().map(RuntimeOperator::Transform),
            RuntimeOperatorSpec::Sink(provider) => provider.create_sink().map(RuntimeOperator::Sink),
        })
        .collect()
}

struct RuntimeChannels {
    inputs: BTreeMap<TaskId, Vec<Receiver<StreamRecord>>>,
    exchanges: BTreeMap<TaskId, ExchangeSet>,
}

impl RuntimeChannels {
    fn new(chain_graph: &ChainGraph, channel_capacity: usize) -> Result<Self> {
        if channel_capacity == 0 {
            return Err(Error::message("channel capacity must be greater than 0"));
        }
        let parallelisms = chain_graph
            .chains
            .iter()
            .map(|chain| (chain.id, chain.parallelism))
            .collect::<BTreeMap<_, _>>();
        let mut inputs: BTreeMap<TaskId, Vec<Receiver<StreamRecord>>> = BTreeMap::new();
        let mut exchanges: BTreeMap<TaskId, ExchangeSet> = BTreeMap::new();
        for edge in &chain_graph.edges {
            let from_parallelism = *parallelisms
                .get(&edge.from)
                .ok_or_else(|| Error::message(format!("chain '{}' has no parallelism", edge.from)))?;
            let to_parallelism = *parallelisms
                .get(&edge.to)
                .ok_or_else(|| Error::message(format!("chain '{}' has no parallelism", edge.to)))?;

            for from_index in 0..from_parallelism {
                let mut senders = Vec::new();
                for to_index in target_subtasks(from_index, to_parallelism, &edge.exchange)? {
                    let (sender, receiver) = bounded(channel_capacity);
                    inputs.entry(TaskId::new(edge.to, to_index)).or_default().push(receiver);
                    senders.push(sender);
                }

                exchanges.entry(TaskId::new(edge.from, from_index)).or_default().add_exchange(
                    edge.stream.output().map(ToString::to_string),
                    Exchange::new(Partitioner::from_edge_exchange(&edge.exchange), senders),
                );
            }
        }
        Ok(Self { inputs, exchanges })
    }

    fn take_inputs(&mut self, task_id: TaskId) -> Vec<Receiver<StreamRecord>> {
        self.inputs.remove(&task_id).unwrap_or_default()
    }

    fn take_exchanges(&mut self, task_id: TaskId) -> ExchangeSet {
        self.exchanges.remove(&task_id).unwrap_or_default()
    }
}

fn target_subtasks(from_index: usize, to_parallelism: usize, exchange: &crate::runtime::EdgeExchange) -> Result<Vec<usize>> {
    if to_parallelism == 0 {
        return Err(Error::message("target chain parallelism must be greater than 0"));
    }

    match exchange {
        crate::runtime::EdgeExchange::Forward => {
            if from_index >= to_parallelism {
                return Err(Error::message(format!(
                    "forward exchange cannot map source subtask {from_index} to target parallelism {to_parallelism}"
                )));
            }
            Ok(vec![from_index])
        }
        crate::runtime::EdgeExchange::Rebalance | crate::runtime::EdgeExchange::KeyBy(_) => Ok((0..to_parallelism).collect()),
    }
}
