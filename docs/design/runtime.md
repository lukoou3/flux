# Runtime

运行时负责把逻辑 DAG 变成线程和 channel。

## Graph

`Graph` 是配置构建后的逻辑图。节点保存 provider，边保存 stream 引用。

```text
source -> transform -> sink
```

支持默认输出和命名输出：

```text
router.vip
router.normal
```

## ChainGraph

`ChainGraph` 决定哪些节点可以放在同一个线程里直接函数调用。

当前合并条件：

- 上下游 parallelism 相同。
- 下游没有 `key_by`。
- 当前节点只有一个下游。
- 下游节点只有一个输入。

可 chain 示例：

```text
events -> update_users -> enrich -> print_sink
```

不能 chain 的分叉示例：

```text
events -> memory_sink
events -> query
```

这种分叉会成为多个 chain，运行在线程之间，没有跨分支顺序保证。

## ExecutionGraph

`ExecutionGraph` 把 chain 展开为 task：

```text
chain_0 parallelism=2
  -> chain_0-0
  -> chain_0-1
```

它还负责创建：

- input receivers
- output exchanges
- chain 间 channel

## ChainTask

`ChainTask` 是单线程执行单元。

如果 chain 以 source 开头：

```text
Source.poll_next()
  -> process downstream operators
  -> emit to exchanges
```

如果 chain 有 input receiver：

```text
Receiver.recv()
  -> process operators
  -> emit to exchanges
```

chain 内部直接函数调用，chain 之间通过 `crossbeam-channel` 传输 `StreamRecord`。

## StreamRecord

```text
Data(RowRef)
End
```

- `Data`：一条数据。
- `End`：一个上游输入结束。

多输入 task 会等待所有输入都结束后，才向下游发送 `End`。

## Exchange And Partitioner

`ExchangeSet` 按输出名选择 exchange：

```text
collector.collect(output, row)
  -> exchange_set.emit(output, row)
  -> partitioner.select(row)
  -> sender.send(StreamRecord::Data(row))
```

当前分区类型：

- `Forward`
- `Rebalance`
- `KeyBy`

`KeyBy` 结构已存在，当前仍按轮询发送；后续需要按字段值 hash。

