# 2026-12-08 快路径成功的连接发布进连接池

## Status

已实施（分支 feat/sidebar_tree_v266r）。补上
[`2026-11-11-singleflight-pool-recovery.md`](2026-11-11-singleflight-pool-recovery.md)
在 release 线上依赖的前提；single-flight 的三项决定不变。

## Context

合并上游 release 线 v2.6.6 后，同一 SSH 主机新建任务弹两次密码，启动恢复时
每个任务各弹一次、最后再多一次；合并前的 main 线只弹一次。

## Evidence

- 上游 v2.6.6 把 pane 入口改成 `lifecycle::connect_shell`：池未命中直接
  `fresh_route`（只认证，不入池），且只在
  `!acquired.reused && channel.allows_auxiliary_channels` 时 `pool::publish`
  （[shell-only-gateway 决定](2026-11-29-shell-only-gateway.md)：「probe 能开
  额外通道才发布」）。main 线的 `authenticated_route` 是认证完成即入池。
- 该标志默认 `false`，由上游 `open_shell_channel` 在集成启动成功处置 `true`。
- fork 快路径 `lifecycle/fast_path.rs` 接管了开 shell，缓存命中 / SFTP 直装 /
  python 安装三条成功分支直接返回，从不置位（合并到 release 线以来该文件
  没有出现过这个标志）——用户 pane 建立的连接永不入池。后台 exec
  （`open_exec_channel_recovered` → `authenticated_route`）认证后仍入池，所以
  最后一个后台消费者弹完才恢复。
- 测试没拦住：`lifecycle/tests.rs` 夹具的 `fixture.connect()` 直接调
  `authenticated_route`（认证即入池），绕过 `connect_shell` 的发布条件；三个
  `connect_shell` 用例覆盖的是单通道网关退路与快路径失败后的委托路径。

## Decision

`fast_path::dispatch_on` 成功返回前置 `channel.allows_auxiliary_channels = true`。
它是三条成功分支的唯一汇合点，与上游在集成启动成功处置位同一形状。

## Rejected alternatives

- 让 `connect_shell` 无条件发布：要改上游函数体（新增合并冲突面），且单通道
  网关的连接会被错误发布。
- 只在 SFTP / python 安装成功处置位、缓存命中分支不置：缓存条目只可能来自
  此前的安装确认（安装必须开过辅助通道）；不置会让同主机留下「首个任务入
  池、其后的缓存命中任务又各弹一次」的半修复状态。
- 三处调用点各置一行：日后再加成功分支容易再漏，规则应只有一份。
- 改夹具 `fixture.connect()` 走 `connect_shell`：会让不涉及 shell 的用例凭空
  多开 PTY，且修的是测试不是产品。

## Consequences

- 缓存命中分支的置位信任同 pool_key 的历史确认；主机此后改成单会话时，池
  条目在后台 exec 开通道失败时由 `open_exec_channel_recovered` 摘除（S1
  自愈），用户 pane 仍拿到 shell。
- 远端 OS 图标探测（`lifecycle::run` 的 `detect_os`）在快路径下恢复——它读
  同一标志，此前恒为 `false`。
- fork 接管上游函数时，必须同步维护上游调用方读取的返回值标志；合并核查
  清单在 singleflight 6 插入点之外增加这一项。

## Validation

- loopback 回归
  `lifecycle::tests::fast_path_success_publishes_the_transport_for_later_panes`：
  缓存命中与 python 安装两条分支各自断言标志位、池条目指向同一传输、第二个
  pane `reused`。SFTP 直装分支与它们共用 `dispatch_on`（loopback 的 SFTP
  对端不支持写，真实主机的 SFTP 行为由端到端验证覆盖）。
- 实机验收：用户 2026-12-08 在 release 包上验收通过（同主机新建任务与启动
  恢复不再重复弹密码）。

## Supersedes

None

## Revisit when

- 上游把发布条件与 shell 能力标志解耦（例如回到认证即入池）时删除本置位。
- fork 快路径按
  [`2026-10-22-fastpath-shell-dispatch.md`](2026-10-22-fastpath-shell-dispatch.md)
  退役时一并移除。
