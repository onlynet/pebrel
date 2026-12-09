# 2026-12-09 关闭当前标签后回到上次访问的标签

## Status

已实施（分支 feat/sidebar_tree_v266r）。不替代任何既有 note：上游
`finish_close_tab` 的下标规则原样保留，本 note 只记录叠在其上的 fork 开关。

## Context

用户 2026-12-09 报告：关掉当前任务后激活的是相邻位置的任务，而不是上一次
访问的那个。查证为上游行为——`finish_close_tab` 保下标（v2.6.6 与
upstream/main 是同一段，blame 467c087dc / f1572c7f7），fork 没有改过这条链路。
用户裁定在 fork 新增「关闭后回到上次访问的标签」并加开关（交互 → 标签与
窗口），默认关；同次把「AI Agent 侧边栏」开关挪到该组「标签栏位置：左侧
边栏」之下。

## Evidence

- 上游落点：`gpui_shell/workspace.rs` 的 `finish_close_tab`——
  `if ix < self.active { self.active -= 1 }` 之后钳到末位；关的是当前标签时
  下标不变，排在后面的标签补位。
- 访问次序上游已经在记：`TabMeta::sidebar_selected`，由
  `mark_sidebar_tab_selected`（`sidebar_groups.rs`）在 `reveal_active_tab` 里
  打点，激活、新建、关闭后的落点都经过它；经典侧栏「最近选中」排序
  （`SidebarTabOrder::Recent`）读同一字段。
- fork 的分组树分支（`tab_scroll.rs` 的 `reveal_active_tab`）早先跳过了
  `mark_sidebar_tab_selected`——行模型用不上，于是分组模式下该字段从未更新。
- `self.active` 的写入点约 20 处（新建、拖拽重排、休眠恢复、runtime API
  聚焦），没有单一的「用户切换」入口；runtime API / 托盘触发的聚焦
  （`residency.rs`）不经过 `reveal_active_tab`。

## Decision

fork 独占模块 `gpui_shell/workspace/tab_recency.rs`；落点逻辑只在上游文件里做
行级插入（`workspace.rs` 的 mod 声明与 `finish_close_tab` 两行、`tab_scroll.rs`
一行）：

1. 落点：`finish_close_tab` 在 `remove_tab_at` 之前记下「被关的是否当前
   标签」，在上游下标修正之后调用 `activate_recent_tab_after_close`。只有
   关的是当前标签、且 `tab_close_recent` 打开时，才把 `active` 改成剩余标签
   里 `sidebar_selected` 最新的一个；其余情况上游结果不动。
2. 访问次序复用 `sidebar_selected`，不另设栈或计数器；分组树分支补上
   `mark_sidebar_tab_selected`。
3. 设置 `tab_close_recent`（布尔，默认关，已开会话即时生效），放在
   「交互 → 标签与窗口」；「AI Agent 侧边栏」开关挪到同组「标签栏位置」之下，
   仅在选「左侧边栏」时显示并缩进一级。

## Rejected alternatives

- 自建标签级 MRU 栈（按 `runtime_id` 或 view 实体）：要在约 20 处
  `self.active` 写入点里挑出「用户切换」逐个打点，合并面大；休眠标签的 view
  实体会换，身份要另找。上游已有的选中时间覆盖了同样的信息。
- 给 runtime API / 托盘聚焦补打点：这些路径本来不揭示侧栏，打点要再动 4 处
  上游行；程序化聚焦算不算「访问」没有用户裁定，先不扩大。
- 用「被关标签的时间戳是否最新」反推它是不是当前标签：未经揭示的当前标签
  （API 聚焦）会被误判，改成在 `remove_tab_at` 之前直接比较下标。
- 把开关做成「相邻 / 上次访问」二选一下拉：要多接 select 的初值、本地化、
  分段、帮助几处表，而用户要的是开关。

## Consequences

- 开关关着时行为与上游逐字一致（含关后台标签）。
- 访问记录不持久化：重启后只有恢复出来的当前标签带时间戳，第一次关闭回落
  到相邻标签。
- 落点是休眠标签时沿用上游的休眠占位，不自动唤醒（与上游落到相邻的休眠
  标签一致）。
- 分组树模式下 `sidebar_selected` 开始被写入：经典侧栏若选「最近选中」排序，
  两种侧栏模式下该排序的依据从此一致。
- runtime API / 托盘触发的聚焦不计入访问次序。
- 标签拖出窗口后源窗口的落点（`windowing.rs` 的 `detach_terminal_tab` 自己
  修正下标）不走这条规则，仍是上游行为。
- 「AI Agent 侧边栏」开关的词条 id 不变（仍在 `settings.appearance` 下，
  只挪位置不改 id）；设置搜索的关键词随之从 appearance 词条移到 interaction
  词条。

## Validation

- 单测：`tab_recency.rs`（取最新选中、未选中的不计数、无记录返回 None）；
  `nebula-settings`（往返、缺键回落、重置）。
- 真实控件回归 `settings_navigation/ui_tests.rs`：默认关时关当前标签仍是
  相邻补位；开启后回到上次访问的标签、关后台标签不动当前标签；分组树侧栏
  同样生效。分组树那条的期望值取原 3 号而不是 0 号——夹具首帧的外观回调会
  走经典分支给 0 号打过点，拿 0 号当期望值时去掉分组分支的打点也照过；去掉
  该打点后此测试失败（落到 0 号），其余两条不受影响。
- 设置页 `settings_pane/tests.rs`：两个开关可搜到并真的写到运行时；「AI
  Agent 侧边栏」行在左侧边栏下缩进渲染、切到顶部后收起。
- 全量回归与实机验收：见 ROADMAP 2026-12-09 条。

## Supersedes

None。

## Revisit when

- 用户要求访问次序跨重启保留：把选中时间写进会话快照（`TabMeta` 的运行时
  字段不写入 session，要单独定格式）。
- 用户要求程序化聚焦也算访问，或拖出窗口后的落点也按访问次序选时。
- 上游改掉 `finish_close_tab` 的下标规则，或换掉 `sidebar_selected` 的打点
  位置时。
