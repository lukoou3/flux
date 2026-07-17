# Configuration

Flux 的配置文件使用 YAML。顶层结构：

```yaml
application:
logging:
memory_tables:
lookups:
sources:
transforms:
sinks:
active_sinks:
```

## Application

```yaml
application:
  name: flux
  parallelism: 1
  channel_capacity: 1024
```

- `name`：应用名，默认 `flux`。
- `parallelism`：默认并行度，默认 `1`，不能为 `0`。
- `channel_capacity`：chain 之间 channel 容量，默认 `1024`，不能为 `0`。

## Sources

### file

按行读取文件，并使用 `format` 解码。

```yaml
sources:
  events:
    type: file
    schema: "id int, name string"
    path: data/events.csv
    format:
      type: csv
```

### inline

在配置里直接写测试数据，适合示例和单元验证。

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
    rows_per_second: -1
    number_of_rows: 2
```

## Lookups

### file lookup

文件维表会在 lookup function `open` 时加载并构建索引。同一个 lookup 表和同一组 join key 会共享已加载索引，避免多并行度下重复占用内存。

```yaml
lookups:
  category_lookup:
    type: file
    schema: "cate_id int, cate_name string"
    path: data/category.csv
    format:
      type: csv
```

SQL 使用：

```sql
select a.id, b.cate_name
from tbl a
left join category_lookup b
on a.cate_id = b.cate_id
```

## Transforms

通用字段：

```yaml
transforms:
  t1:
    type: passthrough
    inputs: [events]
    key_by: [id]
    parallelism: 2
```

- `inputs`：输入流数组。
- `key_by`：进入该 transform 前的分区字段。
- `parallelism`：覆盖默认并行度。

### passthrough

原样输出输入行。

```yaml
transforms:
  pass:
    type: passthrough
    inputs: [events]
```

### filter

按布尔表达式过滤。

```yaml
transforms:
  adults:
    type: filter
    inputs: [events]
    condition: "age >= 18"
```

### query

执行非聚合 SQL 查询，输出 SQL 结果。

```yaml
transforms:
  project:
    type: query
    inputs: [events]
    sql: "select id, upper(name) as name from tbl"
```

### router

按 route 输出到多个命名输出。

```yaml
transforms:
  route:
    type: router
    inputs: [events]
    exclusive: true
    routes:
      - output: vip
        condition: "level = 'vip'"
      - output: normal
```

引用命名输出：

```yaml
sinks:
  vip_print:
    type: print
    inputs: [route.vip]
    format:
      type: json
```

### memory_table_upsert

先用 SQL 生成要写入内存表的行，再写入内存表，最后执行输出 SQL。详见 [Memory Tables](memory-tables.md)。

## Sinks

### print

输出到标准输出。

```yaml
sinks:
  print_sink:
    type: print
    inputs: [project]
    format:
      type: json
```

### memory_table

把输入行按主键写入内存表。

```yaml
sinks:
  users_sink:
    type: memory_table
    inputs: [user_updates]
    table: users
```

注意：如果同一个 source 同时分叉到 `memory_table` sink 和 query，两个分支在线程调度上没有先后保证。需要“写完再查”时，使用 `memory_table_upsert` transform。

## active_sinks

`active_sinks` 决定从哪些 sink 反向构建实际运行 DAG。

```yaml
active_sinks: [print_sink]
```

如果省略或为空，默认激活所有 sink。

