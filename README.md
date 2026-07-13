# Flux

Flux 是一个使用 Rust 编写的单机配置化数据处理引擎原型。它的目标是用较低资源消耗，在单进程内执行类似 Flink 作业配置的 source、transform、sink 数据流任务。

当前项目重点不是实现某个具体业务模型，而是搭建通用执行框架：

- 通过 YAML 配置声明任务 DAG。
- 支持 source、transform、sink 三类算子。
- 支持 chain 划分，把可直接调用的算子合并到同一个 task。
- 支持 chain 之间使用 channel 传递 `StreamRecord`。
- 支持 transform collector 多输出模型。
- 支持 `parallelism > 1` 的 subtask 执行结构。
- 预留 `Exchange / Partitioner`，后续实现真正的 `key_by` hash 分区。

## 当前状态

已实现：

- 配置解析和动态算子配置反序列化。
- `file` source，读取 CSV 行数据。
- `print` sink，输出 JSON 行。
- `passthrough` transform。
- CSV decoder。
- JSON encoder。
- `Graph -> ChainGraph -> ExecutionGraph -> ChainedRunner -> ChainTask` 执行链路。
- `StreamRecord::Data` 和 `StreamRecord::End`。
- `Forward / Rebalance / KeyBy` 分区器结构。
- chain 内直接函数调用，chain 间 `crossbeam-channel` 传递。
- 多 subtask 线程执行，多 input receiver 等待所有上游结束。

未实现或仅占位：

- `query` transform runtime。
- `router` transform runtime。
- SQL/表达式解析和执行。
- lookup runtime。
- JSON decoder。
- CSV encoder。
- 真正基于字段值的 `key_by` hash 分区。
- memory table、state store、持久化存储。

## 快速运行

```powershell
cd C:\rs-projects\flux
cargo test
cargo run -- --config config\simple_passthrough.yaml
```

运行 `simple_passthrough.yaml` 时，输入 `data/example.csv`：

```text
1,Alice
2,Bob
```

输出：

```json
{"id":1,"name":"Alice"}
{"id":2,"name":"Bob"}
```

验证 `parallelism=2` 的示例：

```powershell
cargo run -- --config config\key_by_example.yaml
```

这个示例会构建 3 个 chain：

```text
chain_0: csv_file_source
chain_1: partitioned_pass, parallelism=2
chain_2: print_sink
```

其中 `KeyBy` 当前仍是结构占位，运行时临时按轮询选择下游 subtask。

## 示例配置

最小可运行配置：

```yaml
sources:
  csv_file_source:
    type: file
    schema: "id int, name string"
    path: data/example.csv
    format:
      type: csv

transforms:
  pass:
    type: passthrough
    inputs: [csv_file_source]

sinks:
  print_sink:
    type: print
    inputs: [pass]
    format:
      type: json

active_sinks: [print_sink]
```

## 文档

- [架构说明](docs/architecture.md)
- [配置说明](docs/configuration.md)
- [运行时设计](docs/runtime.md)
- [开发路线](docs/roadmap.md)

## 编码约定

项目源码、配置和文档文件统一使用 UTF-8 no BOM。避免使用 Windows PowerShell 的默认 `UTF8` 写文件方式，因为它可能写入 BOM，导致部分 IDE 或插件误报文件不是 UTF-8。
