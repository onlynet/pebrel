# 2026-12-08 本地端口转发归属主机连接（同主机任务共享）

## Status

已实施（分支 feat/sidebar_tree_v266r）。替代
[`2026-09-26-pane-local-forwarding.md`](2026-09-26-pane-local-forwarding.md) 的
「监听不越过 pane」决定；该 note 的其余部分——复用认证连接、64 并发上限、
回环端点、typed message——不变。

## Context

「端口」弹窗只读发起 pane 自己的 `port_forwards`：同主机的其他任务打开弹窗
看不到转发记录，也不能停止。用户 2026-12-08 要求：同一 SSH 主机的全部任务
看到同一份记录，并且都能添加/删除。随之要定的是归属——创建转发的任务关闭
后转发怎么办。用户裁定：转发归属主机连接。

## Evidence

- 原归属：`TerminalView::port_forwards`（`gpui_shell/terminal/view.rs`）；
  `ssh_dialog.rs` 的弹窗列表、停止按钮与落地路径都只碰这一个 pane。
- 连接是共享的：转发经 `ssh_session/forward.rs` 的 `open_local_forward` 走
  `authenticated_session`，与同主机的 pane 命中同一条池连接。
- 「连接何时没人用」已有权威口径：`singleflight.rs` 的 `PaneLease` 使用计数，
  最后一个 pane 离开即驱逐池条目；所有 SSH pane 的就绪（`lifecycle.rs` 上报
  `SshStage::Ready`）都发生在持租约期间。
- 池条目被驱逐后，转发手里的 `SharedSession` 克隆仍让连接活着：只删池条目
  不回收转发，会留下一个没有入口可管理的监听和一条活着的 SSH 连接。

## Decision

转发归主机连接所有，登记在 fork 独占模块 `ssh_session/host_forwards.rs`
（进程级 `OnceLock` 静态表：目的地串 → `Vec<LocalForward>`）：

1. 弹窗列表、停止、落地一律读写登记，不再读写 pane：同目的地串的全部 pane
   （跨窗口也算）看到同一份列表，都能增删。进行中的那一次建立仍由发起
   pane 的 `port_forward_task` 持有（pane 关闭即取消，沿用原合同）。
2. 生命周期挂在连接上：`LocalForward` 记下建立时命中的 pool_key
   （`authenticated_session` 一并返回池键），`PaneLease::drop` 计数归零时
   回收该池键上的全部转发——与池条目被驱逐同一时刻。
3. 有转发的主机上任务不休眠（`sleep_candidate` 按目的地查登记）：休眠放掉
   连接会连带停掉同主机其他任务正在用的转发。

## Rejected alternatives

- 只在弹窗层汇总各 pane 的转发、归属不变：改动最小，但转发仍随创建它的
  任务关闭而停止——别的任务明明列着这条记录却无声失效。
- 转发独立存活到手动停止：关闭全部同主机任务后仍保活 SSH 连接、占着本地
  端口，且没有入口可管理；重开该主机任务会走第二条连接。
- 挂在工作区（每窗口一张表）：跨窗口移动任务后转发与任务分离，且关闭路径
  要逐个补清理钩子。
- 在池条目上挂回调做回收：要改上游 `pool.rs` / `lifecycle.rs` 的驱逐路径，
  新增合并冲突面。

## Consequences

- 创建转发的任务关闭后转发保留；该主机的最后一个任务断开或关闭（含失败、
  退出）时转发停止——与此前「失败即清转发」的可见行为一致。
- 同一主机以不同目的地串（profile 别名与显式地址）打开的任务列表各自独立；
  回收仍按连接，不会漏。
- 登记不依赖 `cx`，回收点可能在 tokio 工作线程；只做 `JoinHandle::abort`，
  不与 pane 计数表互相持锁。

## Validation

- 单测 `ssh_session/host_forwards/tests.rs`：按目的地列表 / 按本地端口停止、
  按池键跨目的地回收、最后一个 `PaneLease` 释放即回收。
- 弹窗回归 `gpui_shell/workspace/ssh_dialog.rs`：另一任务的弹窗列出同一条
  转发并从这里停止、发起任务再开为空态；落地成功进登记、失败 / 不可用不
  登记；既有用例改读登记。
- 实机验收：待确认（真实 SSH 主机上多任务共享与停止）。

## Supersedes

[`2026-09-26-pane-local-forwarding.md`](2026-09-26-pane-local-forwarding.md) 的
「监听不得越过 pane」与被否决的「全局转发服务」两条。

## Revisit when

- 上游原生引入按主机共享的转发（或持久化 / 自动重连转发）时，跟随上游并
  删除本模块。
- 需要在没有任何任务时保留转发（例如后台服务常驻）：届时先回答「谁来保活
  连接、在哪里管理」。
