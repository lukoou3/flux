use std::collections::BTreeMap;

use crossbeam_channel::{Receiver, Sender, bounded};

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
    pub subtask_index: u16,
}

impl TaskId {
    fn new(chain_id: ChainId, subtask_index: u16) -> Self {
        Self { chain_id, subtask_index }
    }
}

pub(crate) struct ExecutionTask {
    pub name: String,
    pub subtask_index: u16,
    pub subtask_parallelism: u16,
    pub operator_specs: Vec<RuntimeOperatorSpec>,
    pub inputs: Vec<RuntimeInput>,
    pub exchanges: ExchangeSet,
}

pub(crate) struct RuntimeInput {
    pub receiver: Receiver<StreamRecord>,
    pub remaining_ends: usize,
}

impl ExecutionGraph {
    pub fn from_graph(graph: &Graph) -> Result<Self> {
        let chain_graph = ChainGraph::from_graph(graph)?;
        Self::from_chain_graph(graph, &chain_graph)
    }

    pub fn from_chain_graph(graph: &Graph, chain_graph: &ChainGraph) -> Result<Self> {
        let mut channels = RuntimeChannels::new(chain_graph, graph.application.channel_capacity)?;
        let task_count = chain_graph.chains.iter().map(|chain| usize::from(chain.parallelism)).sum();
        let mut tasks = Vec::with_capacity(task_count);

        for chain in &chain_graph.chains {
            let requires_inputs = chain_has_incoming_edges(chain_graph, chain.id);
            let requires_exchanges = chain_has_outgoing_edges(chain_graph, chain.id);
            for subtask_index in 0..chain.parallelism {
                let id = TaskId::new(chain.id, subtask_index);
                tasks.push(ExecutionTask {
                    name: task_name(chain, subtask_index),
                    subtask_index,
                    subtask_parallelism: chain.parallelism,
                    operator_specs: build_chain_operator_specs(graph, chain)?,
                    inputs: take_task_inputs(&mut channels, id, requires_inputs)?,
                    exchanges: take_task_exchanges(&mut channels, id, requires_exchanges)?,
                });
            }
        }

        Ok(Self { tasks })
    }

    pub(crate) fn into_tasks(self) -> Vec<ExecutionTask> {
        self.tasks
    }
}

fn task_name(chain: &Chain, subtask_index: u16) -> String {
    let prefix = chain.nodes.iter().map(|node| node.as_str()).collect::<Vec<_>>().join("-");
    format!("{prefix}-{subtask_index}")
}

fn chain_has_incoming_edges(chain_graph: &ChainGraph, chain_id: ChainId) -> bool {
    chain_graph.edges.iter().any(|edge| edge.to == chain_id)
}

fn chain_has_outgoing_edges(chain_graph: &ChainGraph, chain_id: ChainId) -> bool {
    chain_graph.edges.iter().any(|edge| edge.from == chain_id)
}

fn take_task_inputs(channels: &mut RuntimeChannels, task_id: TaskId, required: bool) -> Result<Vec<RuntimeInput>> {
    match channels.take_inputs(task_id) {
        Some(inputs) if !inputs.is_empty() => Ok(inputs),
        Some(_) | None if required => {
            Err(Error::message(format!("runtime input channels were not created for task {:?}", task_id)))
        }
        Some(inputs) => Ok(inputs),
        None => Ok(Vec::new()),
    }
}

fn take_task_exchanges(channels: &mut RuntimeChannels, task_id: TaskId, required: bool) -> Result<ExchangeSet> {
    match channels.take_exchanges(task_id) {
        Some(exchanges) if !exchanges.is_empty() => Ok(exchanges),
        Some(_) | None if required => Err(Error::message(format!("runtime exchanges were not created for task {:?}", task_id))),
        Some(exchanges) => Ok(exchanges),
        None => Ok(ExchangeSet::default()),
    }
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

impl RuntimeOperatorSpec {
    pub(crate) fn name(&self) -> &str {
        match self {
            RuntimeOperatorSpec::Source(provider) => provider.name(),
            RuntimeOperatorSpec::Transform(provider) => provider.name(),
            RuntimeOperatorSpec::Sink(provider) => provider.name(),
        }
    }
}

struct RuntimeChannels {
    inputs: BTreeMap<TaskId, Vec<RuntimeInput>>,
    exchanges: BTreeMap<TaskId, ExchangeSet>,
}

// Runtime input channels are grouped by input edge and target subtask.
//
// Example:
//
//   left_chain-0  -- edge 0 --> join_chain-0
//   left_chain-1  -- edge 0 --> join_chain-0
//   right_chain-0 -- edge 1 --> join_chain-0
//   right_chain-1 -- edge 1 --> join_chain-0
//
// join_chain-0 receives one RuntimeInput per upstream edge:
//
//   inputs[join_chain-0] = [
//       receiver for edge 0,  // written by left_chain-0 and left_chain-1
//       receiver for edge 1,  // written by right_chain-0 and right_chain-1
//   ]
//
// If join_chain has parallelism 2, join_chain-1 gets its own receivers:
//
//   inputs[join_chain-1] = [
//       receiver for edge 0,
//       receiver for edge 1,
//   ]
//
// So the number of RuntimeInput values for a target subtask is the number of
// upstream edges that can write to it, not the number of upstream subtasks.
//
// Each upstream subtask writer on the same edge increments remaining_ends, so
// an edge receiver is closed only after all writers for that edge and target
// subtask have sent StreamRecord::End.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct InputChannelKey {
    edge_index: usize,
    target_task: TaskId,
}

struct RuntimeChannel {
    sender: Sender<StreamRecord>,
    input_index: usize,
}

struct InputChannelRegistry {
    channel_capacity: usize,
    inputs: BTreeMap<TaskId, Vec<RuntimeInput>>,
    channels: BTreeMap<InputChannelKey, RuntimeChannel>,
}

impl InputChannelRegistry {
    fn new(channel_capacity: usize) -> Self {
        Self {
            channel_capacity,
            inputs: BTreeMap::new(),
            channels: BTreeMap::new(),
        }
    }

    fn add_writer(&mut self, key: InputChannelKey) -> Result<Sender<StreamRecord>> {
        let channel = self.channels.entry(key).or_insert_with(|| {
            let (sender, receiver) = bounded(self.channel_capacity);
            let task_inputs = self.inputs.entry(key.target_task).or_default();
            let input_index = task_inputs.len();
            task_inputs.push(RuntimeInput {
                receiver,
                remaining_ends: 0,
            });
            RuntimeChannel { sender, input_index }
        });

        let task_inputs = self.inputs.get_mut(&key.target_task).ok_or_else(|| {
            Error::message(format!(
                "target task '{:?}' has no input channel for edge {}",
                key.target_task, key.edge_index
            ))
        })?;
        let input = task_inputs.get_mut(channel.input_index).ok_or_else(|| {
            Error::message(format!(
                "target task '{:?}' input channel index {} is missing",
                key.target_task, channel.input_index
            ))
        })?;
        input.remaining_ends += 1;

        Ok(channel.sender.clone())
    }

    fn into_inputs(self) -> BTreeMap<TaskId, Vec<RuntimeInput>> {
        self.inputs
    }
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
        let mut input_channels = InputChannelRegistry::new(channel_capacity);
        let mut exchanges: BTreeMap<TaskId, ExchangeSet> = BTreeMap::new();
        for (edge_index, edge) in chain_graph.edges.iter().enumerate() {
            let from_parallelism = *parallelisms
                .get(&edge.from)
                .ok_or_else(|| Error::message(format!("chain '{}' has no parallelism", edge.from)))?;
            let to_parallelism = *parallelisms
                .get(&edge.to)
                .ok_or_else(|| Error::message(format!("chain '{}' has no parallelism", edge.to)))?;

            for from_index in 0..from_parallelism {
                let mut senders = Vec::new();
                for to_index in target_subtasks(from_index, to_parallelism, &edge.exchange)? {
                    let sender = input_channels.add_writer(InputChannelKey {
                        edge_index,
                        target_task: TaskId::new(edge.to, to_index),
                    })?;
                    senders.push(sender);
                }

                exchanges.entry(TaskId::new(edge.from, from_index)).or_default().add_exchange(
                    edge.stream.output().map(ToString::to_string),
                    Exchange::new(Partitioner::from_edge_exchange(&edge.exchange), senders),
                );
            }
        }
        Ok(Self {
            inputs: input_channels.into_inputs(),
            exchanges,
        })
    }

    fn take_inputs(&mut self, task_id: TaskId) -> Option<Vec<RuntimeInput>> {
        self.inputs.remove(&task_id)
    }

    fn take_exchanges(&mut self, task_id: TaskId) -> Option<ExchangeSet> {
        self.exchanges.remove(&task_id)
    }
}

fn target_subtasks(from_index: u16, to_parallelism: u16, exchange: &crate::runtime::EdgeExchange) -> Result<Vec<u16>> {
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

#[cfg(test)]
mod tests {
    use crate::config::AppConfig;
    use crate::runtime::{ChainGraph, ExecutionGraph, Graph};

    fn parse_config(yaml: &str) -> AppConfig {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn target_receiver_is_created_per_input_edge() {
        let config = parse_config(
            r#"
application:
  parallelism: 2
sources:
  left_source:
    type: file
    schema: "id int"
    path: data/left.csv
    format:
      type: csv
  right_source:
    type: file
    schema: "id int"
    path: data/right.csv
    format:
      type: csv
sinks:
  print_sink:
    type: print
    inputs: [left_source, right_source]
    parallelism: 1
    format:
      type: json
active_sinks: [print_sink]
"#,
        );
        config.validate().unwrap();
        let graph = Graph::from_config(&config).unwrap();
        let chain_graph = ChainGraph::from_graph(&graph).unwrap();
        let execution_graph = ExecutionGraph::from_chain_graph(&graph, &chain_graph).unwrap();

        let left_source_task = execution_graph
            .tasks
            .iter()
            .find(|task| task.name == "left_source-0")
            .unwrap();
        assert!(left_source_task.inputs.is_empty());
        assert!(!left_source_task.exchanges.is_empty());

        let sink_task = execution_graph.tasks.iter().find(|task| task.name == "print_sink-0").unwrap();
        assert_eq!(sink_task.inputs.len(), 2);
        assert_eq!(sink_task.inputs[0].remaining_ends, 2);
        assert_eq!(sink_task.inputs[1].remaining_ends, 2);
        assert!(sink_task.exchanges.is_empty());
    }
}
