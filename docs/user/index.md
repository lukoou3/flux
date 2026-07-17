# User Guide

Flux 使用 YAML 描述单进程数据处理任务。一个任务通常由以下部分组成：

- `memory_tables`：进程内共享内存表，支持写入和 lookup join。
- `lookups`：外部维表，例如文件维表。
- `sources`：输入。
- `transforms`：中间处理。
- `sinks`：输出。
- `active_sinks`：本次运行激活哪些 sink，并从这些 sink 反向构建 DAG。

常用文档：

- [Configuration](configuration.md)：任务配置结构、source、transform、sink、lookup 示例。
- [Memory Tables](memory-tables.md)：内存表、内存表 sink、`memory_table_upsert`、lookup join 示例。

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

运行：

```powershell
cargo run -- config\simple_passthrough.yaml
```

