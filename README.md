# Flux

Flux 是一个使用 Rust 编写的单进程配置化数据处理运行时。它的目标是在资源消耗较低的单机环境中，通过 YAML 配置运行类似 Flink job 的 source、transform、sink 数据流任务。

当前重点是通用执行框架，而不是绑定某个具体业务模型：

- 通过 YAML 描述任务 DAG。
- 支持 source、transform、sink、lookup、memory table。
- 支持 chain 划分：可直接调用的算子会合并到同一个 task。
- chain 之间通过 `crossbeam-channel` 传递 `StreamRecord`。
- 支持 SQL 驱动的 row process operator。
- 支持进程内共享内存表和 lookup join。

## Quick Start

```powershell
cd C:\rs-projects\flux
cargo test
cargo run -- config\simple_passthrough.yaml
```

最小配置示例：

```yaml
sources:
  events:
    type: inline
    schema: "id int, name string"
    data:
      - "1,Alice"
      - "2,Bob"
    format:
      type: csv

sinks:
  print_sink:
    type: print
    inputs: [events]
    format:
      type: json

active_sinks: [print_sink]
```

## Documentation

用户文档：

- [User Guide](docs/user/index.md)
- [Configuration](docs/user/configuration.md)
- [Memory Tables](docs/user/memory-tables.md)

设计文档：

- [Architecture](docs/design/architecture.md)
- [Runtime](docs/design/runtime.md)
- [Memory Table Design](docs/design/memory-table.md)

## Encoding

项目源码、配置和文档统一使用 UTF-8 no BOM。
