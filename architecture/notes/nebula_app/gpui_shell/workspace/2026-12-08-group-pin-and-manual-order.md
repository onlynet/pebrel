# 2026-12-08 侧栏组的置顶与手动顺序（叠加在首见序之上）

## Status

已实施（分支 feat/sidebar_tree_v266r）。不替代
[`2026-10-19-sidebar-local-ssh-split-and-first-seen-order.md`](2026-10-19-sidebar-local-ssh-split-and-first-seen-order.md)
——首见序仍是基线，本 note 只记录其上的用户顺序层。

## Context

用户 2026-12-08 裁定：AI Agent 侧栏的「项目/分支」组要能整组拖动换位（只有
组头是把手；只能落在组的前后，不进组内；拖动时画一条亮横线），并能在组头
置顶（多个置顶组后点的在上，取消置顶回原位）。跨区拖动：在置顶区内拖保持
置顶，拖出置顶区取消置顶，从未置顶区拖进置顶区变置顶。状态只在本次运行内
有效（与组折叠状态同口径）。

## Evidence

- 首见序基线：`gpui_shell/workspace/task_groups.rs` 的 `grouped_rows_with_order`
  （叠加前即原 `grouped_rows`）；折叠状态 `SidebarGroupState` 住在 workspace
  上、不持久化。
- 整组块几何可以直接从行模型推出：`SidebarRow::GroupHeader` 到下一条组头 /
  分区头 / 主机头 / 最近任务行之间的行；窗口化列表的行偏移表 `row_top_offsets`
  已有。
- GPUI 的 click 合成与指针捕获：标签拖拽已有一套「按下登记待命 → 过阈值激活
  → 全窗 occlude 罩层喂 move / 收 up → 根节点续接待命」的机制（`render.rs` /
  `tab_drag.rs`）；行内子元素的 mouse_down 停止冒泡即可既不起拖也不误触行点击
  （分区头 +/⋯ 钮的先例）。
- 组头行级 tooltip 是唯一计时器（2026-11-09 共享时钟），内容按 `chip_hover`
  标志切换。

## Decision

fork 独占：状态与换算在 `task_groups.rs`（`GroupOrder`）与
`task_groups/group_drag.rs`；上游文件只有 `render.rs` 的 5 处行级插入（复用
标签拖拽的罩层与根节点续接 / 捕获释放）。

1. 顺序：每个容器（本地段 / 每台 SSH 主机）各记 `pinned`（下标 0 最上）与
   `manual` 两条组键序列。显示顺序 = 置顶组按 `pinned` 在前 + 其余按 `manual`、
   缺省的保持首见序排在其后。点置顶插到 `pinned` 队首（后点的在上）；取消
   置顶只是摘掉，`manual` 里的位置不动——即「回原位」。
2. 拖动：只有组头是把手，4px 阈值激活；落点按「指针越过几个同层整组块的
   中点」换算成「插到第几个组之前」，天然只落在组边界；落点所在区由线正下方
   的组（没有则最后一个组）是否置顶决定，提交时据此改 `pinned` / `manual`。
   松手才提交；松开事件丢失时下一次无按键移动即取消、不提交。
3. 置顶钮常驻计数右侧，未置顶淡色、置顶高亮；提示与分支 chip 同一行级
   tooltip（`pin_hover` 标志选内容），不另起计时。
4. 序列保留暂时没有任务的组键（组重新出现还在原位、还置顶）；只在容器发生
   拖动时把现存同层组整块重写，缺席键原地不动。

## Rejected alternatives

- 持久化到会话快照 / 设置：要改上游 `session_snapshot` 的格式与恢复路径，合并
  冲突面大，也与折叠状态不一致；用户裁定仅本次运行有效。
- 把整组拖动并进 `TabDrag` 状态机：它绑定 tab 下标、dock 与跨窗撕出，组没有
  这些语义，分支会散落在多处。
- 落点允许进组内（插到某任务前后）：组由 cwd 派生，任务在组内没有可表达的
  顺序语义。
- 拖动自动滚动：当前未做，见 Consequences。

## Consequences

- 没有用户操作时行为与此前一致（首见序）。
- 拖动只能落在当前可见的组边界上；列表溢出时先把目标组滚进来再拖。
- `task_groups.rs` 已到 1920 行，接近 2000 的防灾上限：新测试放
  `task_groups/tests/`，再长要先按职责拆。
- 行模型 `GroupHeader` 多了 `pinned` 字段（逐帧重建，成本不变）。

## Validation

- 单测：`task_groups/tests/order_tests.rs`（置顶序 / 取消回位 / 跨区落点改
  置顶态 / 缺席键保留 / 容器隔离），`task_groups/group_drag/tests.rs`（组块
  几何、落点只在组边界、所在区判定）。
- 真实控件回归 `settings_navigation/ui_tests.rs`：置顶钮在计数右侧且点击换序 /
  回位 / 后点在上；置顶提示走共享时钟（100ms 不出、600ms 出、移开即切回）；
  拖动激活后指到组内任务时指示线仍在组边界、越过中点落到整组之后、松手才
  提交、不误触折叠。
- 全量回归与实机验收：见 ROADMAP 2026-12-08 条。

## Supersedes

None。在
[`2026-10-19-sidebar-local-ssh-split-and-first-seen-order.md`](2026-10-19-sidebar-local-ssh-split-and-first-seen-order.md)
的首见序基线之上叠加，不替代它。

## Revisit when

- 用户要求置顶 / 顺序跨重启保留：届时把 `GroupOrder` 的两条序列写进会话快照，
  并定义组键失效（仓库搬迁）时的回退。
- 需要拖动自动滚动或跨容器移动（本地组拖进 SSH 段）时。
