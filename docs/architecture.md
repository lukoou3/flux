# 架构说明

Flux 的核心目标是把配置文件描述的数据处理任务，转换成单进程内可执行的线程和 channel 网络。

整体链路：

```text
YAML Config
  -> Graph
  -> ChainGraph
  -> ExecutionGraph
  -> ChainedRunner
  -> ChainTask
```

## Graph

`Graph` 是配置解析后的逻辑 DAG。

它负责表达：

- 有哪些 source、transform、sink。
- 算子之间怎么连接。
- 下游引用的是默认输出还是命名输出。
- 每个节点的 schema 和 parallelism。

例如：

```text
csv_file_source -> pass -> print_sink
```

或者 router 多输出：

```text
csv_file_source -> route.passed  -> passed_print_sink
                -> route.default -> default_print_sink
```

`Graph` 中的节点保存 provider，而不是直接保存运行时 operator。这样配置构建阶段和执行阶段可以分开。

## ChainGraph

`ChainGraph` 从 `Graph` 派生，用来决定哪些算子可以合并到同一个 chain。

当前 chain 合并规则比较保守：

- 上下游 parallelism 相同。
- 下游没有 `key_by`。
- 当前节点只有一个下游。
- 下游节点只有一个输入。

可以合并的例子：

```text
csv_file_source -> pass -> print_sink
```

会变成：

```text
chain_0:
  csv_file_source -> pass -> print_sink
```

有 `key_by` 的例子：

```text
csv_file_source -> partitioned_pass -> print_sink
```

会被切成：

```text
chain_0:
  csv_file_source

chain_1:
  partitioned_pass

chain_2:
  print_sink
```

chain 之间的边会带上 exchange 类型：

```text
chain_0 -> chain_1 exchange=key_by(id)
chain_1 -> chain_2 exchange=rebalance
```

## ExecutionGraph

`ExecutionGraph` 是真正运行前的执行图。

它负责：

- 根据 provider 创建真实的 `Source`、`Transform`、`Sink` 实例。
- 把一个 chain 按 parallelism 展开成多个 subtask。
- 创建 subtask 之间的 channel。
- 为每个 task 准备 input receivers 和 output exchanges。

概念上：

```text
Chain
  parallelism = 2

ExecutionGraph
  task chain_1[0]
  task chain_1[1]
```

每个 `ExecutionTask` 都有自己独立的 operator 实例。

## ChainedRunner

`ChainedRunner` 是运行调度入口。

它只负责：

- 接收 `ExecutionGraph`。
- 把每个 `ExecutionTask` 包装成 `ChainTask`。
- 为每个 task 启动一个线程。
- 等待所有线程结束。
- 返回线程执行错误。

它不关心配置解析、schema 推导、operator 处理逻辑和数据分区细节。

## ChainTask

`ChainTask` 是单个线程里真正执行数据处理的单元。

它负责：

- 打开 chain 内所有 operator。
- 如果没有输入 receiver，则要求 chain 以 source 开头。
- 如果有输入 receiver，则阻塞等待上游 `StreamRecord`。
- 对 `StreamRecord::Data(row)` 执行 chain 内 operator。
- 对 `StreamRecord::End` 做结束计数。
- 所有输入结束后，向下游发送 `End`。
- 关闭 operator。

chain 内部是直接函数调用，chain 之间才使用 channel。

## 模块划分

主要模块：

- `app`：程序入口逻辑，加载配置，构建图，启动运行。
- `config`：YAML 配置结构和动态算子配置。
- `core`：核心数据结构，包括 `Value`、`Row`、`Schema`。
- `connector`：source、sink、lookup 的接口和实现。
- `format`：行数据编解码接口和实现。
- `transform`：transform 接口和实现。
- `runtime`：Graph、ChainGraph、ExecutionGraph、Exchange、Task 和 Runner。
- `sql`：SQL/表达式相关模块预留。
- `state`：算子状态预留。
- `memory`：内存表预留。
- `storage`：持久化存储预留。
- `metrics`：指标预留。

## 数据流

一条数据在运行时大致这样流动：

```text
Source.poll_next()
  -> RowRef
  -> Transform.process(row, collector)
  -> Collector.collect(output, row)
  -> ExchangeSet.emit(output, row)
  -> Partitioner.select(row)
  -> Sender.send(StreamRecord::Data(row))
  -> Receiver.recv()
  -> Sink.invoke(row)
```

其中 `RowRef` 是 `Arc<dyn Row>`，用于在线程之间共享行数据，避免复制整行。
