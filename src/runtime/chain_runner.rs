use std::collections::BTreeMap;
use std::thread::JoinHandle;

use crossbeam_channel::{Receiver, Sender, unbounded};

use crate::connector::{Sink, Source};
use crate::core::RowRef;
use crate::error::{Error, Result};
use crate::runtime::{Chain, ChainGraph, ChainId, Graph, NodeKind};
use crate::transform::{Collector, Transform};

type OutputKey = Option<String>;
type OutputSenders = BTreeMap<OutputKey, Vec<Sender<Message>>>;

#[derive(Clone)]
enum Message {
    Data(RowRef),
    End,
}

enum RuntimeOperator {
    Source(Box<dyn Source>),
    Transform(Box<dyn Transform>),
    Sink(Box<dyn Sink>),
}

pub fn run_chained(graph: &Graph) -> Result<()> {
    let chain_graph = ChainGraph::from_graph(graph)?;
    validate_chain_graph(&chain_graph)?;
    let channels = RuntimeChannels::new(&chain_graph)?;
    let mut handles = Vec::with_capacity(chain_graph.chains.len());

    for chain in &chain_graph.chains {
        let operators = build_chain_operators(graph, chain)?;
        let input = channels.input_for(chain.id)?;
        let outputs = channels.outputs_for(chain.id);
        handles.push(spawn_chain(chain.id, operators, input, outputs));
    }

    for handle in handles {
        join_chain(handle)?;
    }
    Ok(())
}

fn validate_chain_graph(chain_graph: &ChainGraph) -> Result<()> {
    for chain in &chain_graph.chains {
        if chain.parallelism != 1 {
            return Err(Error::message(format!(
                "chain runner currently supports parallelism=1 only, {} has parallelism={}",
                chain.id, chain.parallelism
            )));
        }
    }

    let mut incoming_counts: BTreeMap<ChainId, usize> = BTreeMap::new();
    for edge in &chain_graph.edges {
        *incoming_counts.entry(edge.to).or_insert(0) += 1;
    }
    for (chain_id, count) in incoming_counts {
        if count > 1 {
            return Err(Error::message(format!(
                "chain runner currently supports at most one input channel per chain, {chain_id} has {count}"
            )));
        }
    }
    Ok(())
}

fn build_chain_operators(graph: &Graph, chain: &Chain) -> Result<Vec<RuntimeOperator>> {
    let mut operators = Vec::with_capacity(chain.nodes.len());
    for node_id in &chain.nodes {
        let node = graph
            .nodes
            .get(node_id)
            .ok_or_else(|| Error::message(format!("node '{node_id}' is not in graph")))?;
        match node.kind() {
            NodeKind::Source => {
                let source = node
                    .provider
                    .as_source()
                    .ok_or_else(|| Error::message(format!("node '{node_id}' is not a source")))?
                    .create_source()?;
                operators.push(RuntimeOperator::Source(source));
            }
            NodeKind::Transform => {
                let transform = node
                    .provider
                    .as_transform()
                    .ok_or_else(|| Error::message(format!("node '{node_id}' is not a transform")))?
                    .create_transform()?;
                operators.push(RuntimeOperator::Transform(transform));
            }
            NodeKind::Sink => {
                let sink = node
                    .provider
                    .as_sink()
                    .ok_or_else(|| Error::message(format!("node '{node_id}' is not a sink")))?
                    .create_sink()?;
                operators.push(RuntimeOperator::Sink(sink));
            }
        }
    }
    Ok(operators)
}

fn spawn_chain(
    chain_id: ChainId,
    mut operators: Vec<RuntimeOperator>,
    input: Option<Receiver<Message>>,
    outputs: OutputSenders,
) -> JoinHandle<Result<()>> {
    std::thread::Builder::new()
        .name(chain_id.to_string())
        .spawn(move || run_chain_task(&mut operators, input, outputs))
        .expect("failed to spawn chain task")
}

fn run_chain_task(operators: &mut [RuntimeOperator], input: Option<Receiver<Message>>, outputs: OutputSenders) -> Result<()> {
    open_operators(operators)?;
    let result = match input {
        Some(receiver) => run_input_chain(operators, receiver, &outputs),
        None => run_source_chain(operators, &outputs),
    };
    let close_result = close_operators(operators);
    result.and(close_result)
}

fn run_source_chain(operators: &mut [RuntimeOperator], outputs: &OutputSenders) -> Result<()> {
    let Some(RuntimeOperator::Source(_)) = operators.first() else {
        return Err(Error::message("source chain must start with a source operator"));
    };

    loop {
        let row = match &mut operators[0] {
            RuntimeOperator::Source(source) => source.poll_next()?,
            _ => unreachable!("checked above"),
        };
        let Some(row) = row else {
            send_end(outputs)?;
            break;
        };
        process_operators(&mut operators[1..], row, outputs)?;
    }
    Ok(())
}

fn run_input_chain(operators: &mut [RuntimeOperator], receiver: Receiver<Message>, outputs: &OutputSenders) -> Result<()> {
    for message in receiver {
        match message {
            Message::Data(row) => {
                process_operators(operators, row, outputs)?;
            }
            Message::End => {
                send_end(outputs)?;
                break;
            }
        }
    }
    Ok(())
}

fn process_operators(operators: &mut [RuntimeOperator], row: RowRef, outputs: &OutputSenders) -> Result<()> {
    let Some((operator, rest)) = operators.split_first_mut() else {
        return send_row(outputs, None, row);
    };

    match operator {
        RuntimeOperator::Source(_) => Err(Error::message("source operator is only supported at the start of a source chain")),
        RuntimeOperator::Transform(transform) => {
            let mut collector = ChainCollector { rest, outputs };
            transform.process(row, &mut collector)
        }
        RuntimeOperator::Sink(sink) => sink.invoke(row.as_ref()),
    }
}

fn open_operators(operators: &mut [RuntimeOperator]) -> Result<()> {
    for operator in operators {
        match operator {
            RuntimeOperator::Source(source) => source.open()?,
            RuntimeOperator::Transform(transform) => transform.open()?,
            RuntimeOperator::Sink(sink) => sink.open()?,
        }
    }
    Ok(())
}

fn close_operators(operators: &mut [RuntimeOperator]) -> Result<()> {
    for operator in operators.iter_mut().rev() {
        match operator {
            RuntimeOperator::Source(source) => source.close()?,
            RuntimeOperator::Transform(transform) => transform.close()?,
            RuntimeOperator::Sink(sink) => sink.close()?,
        }
    }
    Ok(())
}

fn send_row(outputs: &OutputSenders, output: Option<&str>, row: RowRef) -> Result<()> {
    let key = output.map(ToString::to_string);
    let Some(senders) = outputs.get(&key) else {
        return Ok(());
    };
    for sender in senders {
        sender
            .send(Message::Data(row.clone()))
            .map_err(|err| Error::message(format!("failed to send row to downstream chain: {err}")))?;
    }
    Ok(())
}

fn send_end(outputs: &OutputSenders) -> Result<()> {
    for senders in outputs.values() {
        for sender in senders {
            sender
                .send(Message::End)
                .map_err(|err| Error::message(format!("failed to send end to downstream chain: {err}")))?;
        }
    }
    Ok(())
}

struct ChainCollector<'a> {
    rest: &'a mut [RuntimeOperator],
    outputs: &'a OutputSenders,
}

impl Collector for ChainCollector<'_> {
    fn collect(&mut self, output: Option<&str>, row: RowRef) -> Result<()> {
        if output.is_some() {
            if !self.rest.is_empty() {
                return Err(Error::message(
                    "named transform output cannot continue inside the current linear chain yet",
                ));
            }
            return send_row(self.outputs, output, row);
        }
        process_operators(self.rest, row, self.outputs)
    }
}

fn join_chain(handle: JoinHandle<Result<()>>) -> Result<()> {
    match handle.join() {
        Ok(result) => result,
        Err(_) => Err(Error::message("chain task panicked")),
    }
}

struct RuntimeChannels {
    inputs: BTreeMap<ChainId, Receiver<Message>>,
    outputs: BTreeMap<ChainId, OutputSenders>,
}

impl RuntimeChannels {
    fn new(chain_graph: &ChainGraph) -> Result<Self> {
        let mut inputs = BTreeMap::new();
        let mut outputs: BTreeMap<ChainId, OutputSenders> = BTreeMap::new();
        for edge in &chain_graph.edges {
            let (sender, receiver) = unbounded();
            if inputs.insert(edge.to, receiver).is_some() {
                return Err(Error::message(format!(
                    "chain runner currently supports at most one input channel per chain, {} has multiple",
                    edge.to
                )));
            }
            outputs
                .entry(edge.from)
                .or_default()
                .entry(edge.stream.output().map(ToString::to_string))
                .or_default()
                .push(sender);
        }
        Ok(Self { inputs, outputs })
    }

    fn input_for(&self, chain_id: ChainId) -> Result<Option<Receiver<Message>>> {
        Ok(self.inputs.get(&chain_id).cloned())
    }

    fn outputs_for(&self, chain_id: ChainId) -> OutputSenders {
        self.outputs.get(&chain_id).cloned().unwrap_or_default()
    }
}
