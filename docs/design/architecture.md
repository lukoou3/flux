# Architecture

Flux 的核心目标是把 YAML 配置描述的数据处理任务，转换成单进程内的可执行 DAG。

整体链路：

```text
YAML Config
  -> Graph
  -> ChainGraph
  -> ExecutionGraph
  -> ChainedRunner
  -> ChainTask
```

## Module Boundaries

- `app`：加载配置，初始化日志，构建图并启动运行。
- `config`：顶层配置模型和 source/transform/sink/lookup 配置 trait。
- `core`：数据模型、schema、表达式、逻辑计划、SQL 分析工具。
- `sql`：SQL 文本解析。
- `connector`：source、sink、lookup 的运行时接口和实现。
- `format`：decoder/encoder。
- `transform`：中间算子和可复用 row process operator。
- `runtime`：Graph、ChainGraph、ExecutionGraph、Exchange、Task、Runner。
- `memory`：进程内共享内存表。
- `state`：单算子状态预留。
- `storage`：持久化预留。

## Config And Provider

配置结构只负责反序列化和构建 provider：

```text
Config -> Provider -> Runtime Operator
```

例如：

```text
FileSourceConfig -> FileSourceProvider -> FileSource
PrintSinkConfig  -> PrintSinkProvider  -> PrintSink
```

这样配置构建阶段和运行阶段分离。`ExecutionGraph` 会按 subtask 创建真正运行的 operator 实例。

## Row Processing

非聚合 SQL 处理复用 `ProcessOperator`：

```text
LogicalPlan -> ProcessOperator chain
```

当前复用它的算子包括：

- `query`
- `router` route query
- `memory_table_upsert`

这样不会让 `router` 或 `memory_table_upsert` 去套一层 `QueryTransform`，而是直接复用底层 row 处理 operator。

## Connector Config Layout

connector 的 typetag 配置放在各自模块的 `config.rs`：

```text
connector/file/config.rs
  FileSourceConfig
  FileLookupConfig

connector/memory/config.rs
  MemoryTableSinkConfig
```

运行时实现文件只保留 source、sink、lookup function/provider 的实现。

