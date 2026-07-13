# 配置说明

Flux 使用 YAML 配置描述一个 job。顶层结构当前支持：

```yaml
lookups:
sources:
transforms:
sinks:
active_sinks:
```

当前 runtime 主要支持 `sources`、`transforms`、`sinks`、`active_sinks`。`lookups` 可以解析，但运行时尚未接入。

## Source

source 定义输入数据。

当前已实现：

- `type: file`
- `format.type: csv`

示例：

```yaml
sources:
  csv_file_source:
    type: file
    schema: "id int, name string"
    path: data/example.csv
    format:
      type: csv
```

字段说明：

- `type`：source 类型。
- `schema`：输入行 schema。
- `path`：文件路径。
- `format`：输入格式。

schema 当前支持类型：

- `int`
- `long`
- `float`
- `double`
- `boolean`
- `string`

## Transform

transform 定义中间处理算子。

通用字段：

```yaml
transforms:
  transform_name:
    type: passthrough
    inputs: [source_or_transform]
    key_by: [id]
    parallelism: 2
```

字段说明：

- `type`：transform 类型。
- `inputs`：输入流数组。
- `key_by`：进入该 transform 前需要按字段重分区。
- `parallelism`：该 transform 的并行度。

当前已实现 runtime：

- `passthrough`

已解析但 runtime 未实现：

- `query`
- `router`

### passthrough

原样输出输入 row。

```yaml
transforms:
  pass:
    type: passthrough
    inputs: [csv_file_source]
```

### query

当前只解析配置，runtime 未实现。

```yaml
transforms:
  query:
    type: query
    inputs: [csv_file_source]
    sql: "select id, name from tbl"
```

### router

当前只解析配置，runtime 未实现。

```yaml
transforms:
  route:
    type: router
    inputs: [csv_file_source]
    exclusive: true
    routes:
      - output: passed
        condition: "id % 2 == 0"
      - output: default
```

设计语义：

- `exclusive: true` 表示类似 `if / else if / else`。
- `exclusive: false` 表示每个 route 独立判断。
- route 没有 condition 时表示默认匹配。

命名输出通过 `transform.output` 引用：

```yaml
sinks:
  passed_print_sink:
    type: print
    inputs: [route.passed]
```

## Sink

sink 定义输出。

当前已实现：

- `type: print`
- `format.type: json`

示例：

```yaml
sinks:
  print_sink:
    type: print
    inputs: [pass]
    format:
      type: json
```

字段说明：

- `type`：sink 类型。
- `inputs`：输入流数组。当前 sink runtime 主要按单输入使用。
- `format`：输出格式。

## active_sinks

`active_sinks` 决定本次 job 从哪些 sink 反向构建可达 DAG。

```yaml
active_sinks: [print_sink]
```

如果有多个 active sink，会构建多个 sink 可达的合并图。

## 输入引用

默认输出：

```yaml
inputs: [pass]
```

命名输出：

```yaml
inputs: [route.passed]
```

source 不能带命名输出。

## 示例配置

当前目录下包含：

- `config/simple_passthrough.yaml`：最小可运行示例。
- `config/key_by_single_parallelism_example.yaml`：单并发 key_by 切 chain 示例。
- `config/key_by_example.yaml`：`parallelism=2` 示例。
- `config/router_example.yaml`：router 多输出配置示例，runtime 未实现。
- `config/simple_example.yaml`：query 配置示例，runtime 未实现。
- `config/lookup_example.yaml`：lookup 和 query join 配置示例，runtime 未实现。
