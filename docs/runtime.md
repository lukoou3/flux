# 运行时设计

Flux 当前运行时围绕 task、channel、record、exchange 构建。

## StreamRecord

chain 之间传输的单位是 `StreamRecord`：

```rust
pub(crate) enum StreamRecord {
    Data(RowRef),
    End,
}
```

含义：

- `Data(RowRef)`：一条数据。
- `End`：某个上游输入结束。

`RowRef` 是 `Arc<dyn Row>`，用于跨线程共享行数据。

## Channel

chain task 之间使用 `crossbeam-channel` 传输 `StreamRecord`。

```text
upstream task
  sender.send(StreamRecord::Data(row))
    |
    v
channel
    |
    v
downstream task
  receiver.recv()
```

source 读完输入后，会向下游发送 `End`。下游 task 收到所有输入的 `End` 后才结束。

## Collector

transform 不直接返回 row，而是写入 collector：

```rust
pub trait Transform: Send {
    fn process(&mut self, row: RowRef, collector: &mut dyn Collector) -> Result<()>;
}

pub trait Collector {
    fn collect(&mut self, output: Option<&str>, row: RowRef) -> Result<()>;
}
```

这样可以自然支持：

- 0 条输出，例如 filter。
- 1 条输出，例如 map、passthrough。
- 多条输出，例如 flatMap。
- 命名输出，例如 router side output。

默认输出使用 `None`，命名输出使用 `Some("output_name")`。

## ExchangeSet

`ExchangeSet` 是一个 task 的输出边集合。

当 transform 调用：

```rust
collector.collect(output, row)
```

运行时会调用：

```text
ExchangeSet.emit(output, row)
```

`ExchangeSet` 根据 output 名称找到对应 exchange。

## Exchange

`Exchange` 表示一条逻辑输出边的运行时发送结构。

它包含：

- `Partitioner`
- 下游 task 的 `Sender<StreamRecord>` 列表

执行过程：

```text
Exchange.emit(row)
  -> Partitioner.select(row, sender_count)
  -> sender.send(StreamRecord::Data(row))
```

## Partitioner

当前支持三种结构：

```rust
pub(crate) enum Partitioner {
    Forward,
    Rebalance { next: usize },
    KeyBy { keys: Vec<String>, next: usize },
}
```

当前语义：

- `Forward`：发送给同 index 的下游 subtask。
- `Rebalance`：轮询发送给下游 subtask。
- `KeyBy`：结构已经预留，目前临时轮询，后续改成按 key hash。

真正的 `KeyBy` 后续需要：

- 根据 `keys` 从 row 中取字段值。
- 按字段值计算 hash。
- 使用 `hash % downstream_parallelism` 选择下游 subtask。

## Subtask

一个 chain 可以展开成多个 subtask。

例如：

```yaml
transforms:
  partitioned_pass:
    type: passthrough
    inputs: [csv_file_source]
    key_by: [id]
    parallelism: 2
```

会生成：

```text
partitioned_pass-0
partitioned_pass-1
```

线程命名规则：

```text
operator1-operator2-subtask_index
```

例如：

```text
csv_file_source-0
partitioned_pass-0
partitioned_pass-1
print_sink-0
```

如果一个 chain 内有多个算子：

```text
csv_file_source-pass-print_sink-0
```

## 多输入结束语义

一个 task 可以有多个 input receiver。

task 会使用 `crossbeam_channel::Select` 等待任意输入：

- 收到 `Data(row)`：处理 row。
- 收到 `End`：移除该 receiver。
- 所有 receiver 都结束：向下游发送 `End`，然后关闭自身 operator。

这让 `parallelism=2` 的上游汇入 `parallelism=1` 的 sink 成为可能。

## 当前限制

- source parallelism 当前固定为 1。
- router/query runtime 未实现。
- sink 多输入语义只是运行时 receiver 支持，配置和算子语义仍需继续完善。
- `KeyBy` 暂未按字段 hash。
- 错误取消和任务级 stop signal 尚未实现。
