# Memory Table Design

内存表位于 `src/memory`，用于进程内共享、可更新、可 lookup 的维表。

## Structure

```rust
pub struct MemoryTableManager {
    tables: Arc<RwLock<HashMap<String, MemoryTableRef>>>,
}

pub type MemoryTableRef = Arc<RwLock<MemoryTable>>;

pub struct MemoryTable {
    name: String,
    schema: Schema,
    primary_key: Vec<usize>,
    rows: HashMap<TableKey, RowRef>,
    indexes: HashMap<IndexKey, HashMap<TableKey, Vec<TableKey>>>,
}
```

含义：

- `MemoryTableManager` 管理全部内存表。
- `MemoryTableRef` 让多个算子共享同一张表。
- `rows` 是主表，按主键保存行。
- `indexes` 是动态二级索引。

## Primary Rows

表：

```text
users(id int, phone string, name string)
primary_key = [id]
```

数据：

```text
[1, "100", "Alice"]
[2, "200", "Bob"]
```

主表：

```text
[1] -> RowRef([1, "100", "Alice"])
[2] -> RowRef([2, "200", "Bob"])
```

## Secondary Index

当 SQL 使用非主键字段 join：

```sql
left join users b on a.phone = b.phone
```

会动态创建索引：

```text
IndexKey([phone_index])
  "100" -> [[1]]
  "200" -> [[2]]
```

二级索引里保存主键，不直接保存行。查询时再通过主键回到 `rows` 取最新行。

## Upsert

`upsert(row)` 流程：

```text
1. 校验 row 字段数等于 schema 字段数。
2. 从 row 提取主键。
3. 如果旧 row 存在且整行相同，直接返回。
4. 如果旧 row 存在且有变化，从所有二级索引删除旧索引项。
5. 更新 rows。
6. 把新 row 加入所有已存在二级索引。
```

当前二级索引 bucket 使用 `Vec<TableKey>`。删除旧主键时用 `retain`，对高基数字段通常足够；后续如果出现低基数大桶，可以改成 small vec 到 hash set 的自适应结构。

## Lookup

主键查询：

```text
rows.get(primary_key)
```

二级索引查询：

```text
index.get(index_key)
  -> primary_keys
  -> rows.get(primary_key)
  -> Vec<RowRef>
```

lookup 返回多行，因为非唯一索引可能命中多条记录。

## Runtime Integration

`memory_tables` 在 `GraphBuilder` 阶段注册：

```text
memory_tables config
  -> MemoryTableManager
  -> Session lookup relation
  -> BuildContext.lookups
```

所以 SQL 可以直接 join 内存表名。

`memory_table_upsert` transform 的执行顺序：

```text
upsert operator emits rows
  -> TableUpsertCollector writes memory table
  -> output operator emits downstream rows
```

写锁只在单次 upsert 时持有。`output.sql` 如果 lookup 同一张表，会在写入完成后再拿读锁。

