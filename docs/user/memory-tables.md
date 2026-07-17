# Memory Tables

内存表是进程内共享的可更新表，用来替代单机环境中的外部共享维表。它不做跨进程共享，也暂时不做持久化。

## Define Table

```yaml
memory_tables:
  users:
    schema: "id int, phone string, name string"
    primary_key: [id]
```

- `schema`：表结构。
- `primary_key`：主键字段，支持一个或多个字段。

内存表启动时会注册到 SQL session，因此可以直接在 SQL 里 join 表名。

## Write With Sink

`memory_table` sink 会把输入行按主键 upsert 到内存表。输入 schema 必须等于内存表 schema。

```yaml
sinks:
  users_sink:
    type: memory_table
    inputs: [user_updates]
    table: users
```

这种写法适合旁路写表。它是 sink，和其他分支没有顺序保证。

## Write Then Query

如果需要同一条流中“先写内存表，再查询内存表”，使用 `memory_table_upsert` transform。

```yaml
transforms:
  update_and_enrich:
    type: memory_table_upsert
    inputs: [events]
    upsert:
      table: users
      sql: |
        select user_id as id,
               phone,
               name
        from tbl
    output:
      sql: |
        select a.user_id,
               b.name
        from tbl a
        left join users b
        on a.user_id = b.id
```

执行顺序固定为：

```text
upsert.sql -> write memory table -> output.sql -> collect output
```

`upsert.sql` 输出多少行，就写入多少行。`output.sql` 可以 lookup 刚刚写入的内存表。

## Lookup Join

主键 join 会直接查主表：

```sql
select a.user_id, b.name
from tbl a
left join users b
on a.user_id = b.id
```

非主键 join 会动态创建二级索引：

```sql
select a.phone, b.name
from tbl a
left join users b
on a.phone = b.phone
```

索引创建后，后续 upsert 会同步维护索引。

## Complete Example

```yaml
memory_tables:
  users:
    schema: "id int, phone string, name string"
    primary_key: [id]

sources:
  events:
    type: inline
    schema: "user_id int, phone string, name string"
    data:
      - "1,100,Alice"
    format:
      type: csv

transforms:
  update_users:
    type: memory_table_upsert
    inputs: [events]
    upsert:
      table: users
      sql: "select user_id as id, phone, name from tbl"
    output:
      sql: "select a.user_id, b.name from tbl a left join users b on a.user_id = b.id"

sinks:
  print_sink:
    type: print
    inputs: [update_users]
    format:
      type: json

active_sinks: [print_sink]
```

