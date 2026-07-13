# 开发路线

本文记录当前工程的基础架构进展和建议后续方向。

## 已完成

基础数据结构：

- `Value`
- `Row`
- `GenericRow`
- `JoinedRow`
- `Schema`

格式接口：

- `Decoder`
- `Encoder`
- CSV decoder
- JSON encoder

配置系统：

- YAML 任务配置。
- typetag 动态反序列化。
- source、transform、sink 配置抽象。
- lookup 配置预留。

运行时：

- `Graph`
- `ChainGraph`
- `ExecutionGraph`
- `ChainedRunner`
- `ChainTask`
- `StreamRecord`
- `ExchangeSet`
- `Exchange`
- `Partitioner`
- subtask 线程执行。
- 多 input receiver 结束语义。

已可运行算子：

- file source with CSV decoder
- passthrough transform
- print sink with JSON encoder

## 建议下一步

### 1. 完善 key_by hash

当前 `KeyBy` 仍然使用轮询。

建议新增：

- 根据 schema 找字段 index。
- 从 row 中读取 key 字段。
- 支持多个 key 组合 hash。
- `hash % downstream_parallelism` 选择 subtask。

需要考虑：

- `Null` 如何 hash。
- float/double 是否允许作为 key。
- string 使用 `ArcStr` 时 hash 行为。

### 2. Provider 输出描述

当前 provider 能返回 output schema，但还缺统一的 output 描述结构。

可以增加：

```rust
struct OutputPort {
    name: Option<String>,
    schema: Schema,
}
```

用于：

- 校验下游引用 output 是否存在。
- 校验 named output。
- 后续生成更清楚的 plan 展示。

### 3. Runtime 错误和取消机制

当前某个 task 出错后，runner 会在 join 时返回错误，但其他 task 没有统一取消信号。

后续建议增加：

- job cancel token。
- task panic/error 后通知其他 task 停止。
- source 读取错误时关闭下游。
- receiver 断开时区分正常结束和异常结束。

### 4. Query/表达式引擎

query 和 router 都依赖表达式执行。

可以二选一：

- 自研 SQL parser 和物理表达式。
- 接入 VRL 作为表达式执行引擎。

建议先定义内部表达式接口，再决定前端语法：

```rust
trait ValueExpr {
    fn eval(&self, row: &dyn Row) -> Result<Value>;
}

trait BoolExpr {
    fn eval(&self, row: &dyn Row) -> Result<bool>;
}
```

### 5. Router runtime

router 不需要单独临时解析表达式，等表达式引擎确定后实现。

目标语义：

- `exclusive=true`：匹配一个 route 后停止。
- `exclusive=false`：所有 route 独立判断。
- 无 condition 的 route 作为默认匹配。
- 命名输出通过 collector 输出。

### 6. Lookup 和 Memory Table

建议区分：

- `lookup`：可扩展外部维表来源。
- `memory`：进程内共享内存表。
- `state`：单算子状态，一般和 key_by 后的算子绑定。

后续可以先实现内存表：

- 主键查询。
- 二级索引。
- 更新和删除。
- 可选持久化快照。

### 7. 文件格式补齐

待实现：

- JSON decoder。
- CSV encoder。
- JSONL source 场景。
- schema 和 format 更严格校验。

## 当前不急于实现

- Ignite 兼容。
- 跨进程维表共享。
- Kafka connector。
- 分布式执行。
- checkpoint barrier。
- watermark。

这些能力可以等单机 runtime 模型稳定后再考虑。
