# 2026-12-09 分组侧栏的滚动基准、折叠组自动展开与删除锚定

## Status

已实施（分支 feat/sidebar_tree_v266r，c531de87 + 67ef0e1d）。不替代任何既有
note；修订的是 2a0d1547（2026-11-06）留在代码注释里的合同「分组侧栏的
reveal 不写回 `tabs_scroll`」。实机验收待做。

## Context

用户 2026-12-09 报告：AI Agent 侧栏下点系统通知切到该任务后，再点侧栏里
其他可见任务，列表跳动；「滚一下滚轮再点」不跳。

分组侧栏（`ai_agent_sidebar` 开）的滚动窗口由两份状态决定：

- 持久基准 `tabs_scroll`（行索引）：滚轮、拖 thumb、钳制写它。
- `tabs_scroll_pending_reveal`：`reveal_active_tab` 的分组分支只置位。

render 侧 `rows_window` 在 pending 时把 active 行滚入视口，但不回写基准。
2a0d1547 为避免经典任务口径的钳制把用户位置拉回，取消了事件路径写回，于是
render 的揭示结果从未成为后续 reveal 的基准。pending 只由滚轮和拖 thumb
清除（激活后每帧都走揭示分支），切到滚动窗口外的标签后，视觉位置与基准
脱钩，下一次 reveal 以旧基准重算。

同一次核查确认的另外两处：

- 揭示分支在 active 行不在行模型里时回落到第 0 行：用户折叠当前任务所在组
  后，列表每帧被拉到顶部。
- 结构删除（关闭、拖到别的窗口）不调整基准：被删任务在滚动窗口上方时，
  之上的内容整体上移 1–3 行。

用户裁定：切到折叠组内的任务时自动展开它的分组链；删除锚定一并修。

## Evidence

- 根因链：`tab_scroll.rs` 的 `reveal_active_tab`（只置 pending）、`rows_window`
  （揭示不回写、找不到行回落 0）、`on_tabs_wheel` / `press_tabs_scrollbar`
  （仅有的两个清 pending 处）；通知入口 `windowing.rs` 的 `focus_notification`
  → `activate_tab` → `reveal_active_tab`。
- 关闭标签的核查（纯函数内存推演，行高 26/64、行距 8）：行数收缩使基准越过
  精确上限时**不跳**——render 钳到上限，下一次 reveal 的结果经 clamp 恒回到
  上限；关**当前**标签后回退到窗口外的标签才跳，与通知入口同款。一屏仅放
  1–2 行的极矮视口下才可能出现 `reveal_row` 返回 0 的跳顶。
- 切换 `ai_agent_sidebar` 时两种口径（行索引 / 任务索引）错位**不是可见
  问题**：两个方向的 reveal 各自把基准收回本口径，当前任务可见，无残留。
- 「这是一次切换」的判定依据：`mark_sidebar_tab_selected`（上游）在
  `last_selected` 变化时打点，`TabId::default()` 生成唯一 id，调用点只有
  `reveal_active_tab` 两处。
- 通知入口在测试里必须走真实开窗路径：`focus_notification` 查窗口注册表，
  通用夹具手工建窗不登记，入口静默返回。

## Decision

1. **render 回写实际窗口起点**：列表槽的 canvas prepaint 回调里，把本帧按行
   模型算出的窗口起点回写 `tabs_scroll`（`sync_tabs_scroll_to`）。先于视口
   探针 `remember_tabs_list_bounds`，否则会被同帧按新视口做的钳制覆盖；视口
   未量到或窗口放不下一行时不写（`reveal_row` 对此返回 0，回写会让基准在 0
   与末位间翻转）；不 notify，本帧输出不变。render 仍不主动改变用户看到的
   窗口。
2. **找不到 active 行只钳制**：`rows_window` 在 active 行不在行模型里时退回
   `clamp_row_scroll`，不再回落到第 0 行。
3. **切到折叠组内的任务时自动展开**：`mark_sidebar_tab_selected` 返回「是否
   换到另一个标签」，`reveal_active_tab` 据此调用 `expand_active_tab_groups`
   （「当前任务」分区 → SSH 分区 → 主机头 → 项目组）。通知入口
   `focus_notification` 额外展开一次，覆盖「当前标签没变」的通知。
4. **删除锚定**：`anchor_before_removal` / `anchor_after_removal` 包住
   `remove_tab_at`，被删块（条目，及组清空时紧邻其上的组头 / 主机头 /
   分区头）位于窗口顶之上的行数从基准里扣掉。接入 `finish_close_tab`（所有
   关闭入口的汇合点）与 `detach_terminal_tab`（拖到已有窗口）。

## Rejected alternatives

- **事件路径现算并写回**：`reveal_active_tab` 的调用点都先改了 `self.active`，
  事件路径算出的是新 active 的揭示而不是画面；reveal 之后视口或行模型再变
  （resize、新标签换组）仍会脱钩，回写点还得逐个论证调用点的行模型时序。
- **prepaint 里同时清 pending**：会改掉「激活后 active 始终保持在视口」的
  既有语义，经典侧栏也是滚轮才清。
- **加锚点字段**（记上次揭示的任务，reveal 时现算画面起点）：要加字段并
  依赖每个调用点的次序；`finish_close_tab` 里锚点任务自己被关、行模型在同一
  update 内变化时失效，而这正是要覆盖的入口。
- **把自动展开放到 render 侧**：展开是状态变更，render 是 `&self`。
- **所有 reveal 一律展开**：设置热应用、移动标签、关后台标签、关设置页时
  active 没变，会把用户刚折叠的组又打开。
- **按 `self.active` 下标是否变化判定切换**：插入、删除、移动都会改下标而
  不是换标签；按 view 实体判定在关闭首个 pane 时失效。
- **给经典侧栏同步修删除上移**：上游路径，fork 原则是经典侧栏 main 原样。
- **切换侧栏模式时做两种口径的换算**：没有可见问题，收益不抵代码。
- **通用滚动锚定（标签换组、新建插入上方）**：另立任务，本次只覆盖结构
  删除。

## Consequences

- 行为变化（仅分组侧栏）：
  - 切到滚动窗口外的标签后再点可见任务，列表不动；resize 后基准仍与窗口
    同步。
  - 用户折叠当前任务所在组后列表不再跳顶，组保持折叠，直到下一次换到组内
    任务或点它的通知。
  - 关闭或拖走滚动窗口上方的任务后，窗口里的内容不再上移。
  - 换到折叠组里的任务（通知、快捷键、顶栏、关闭当前标签后的回退、新建
    落入折叠组）时自动展开整条分组链。
- 尺寸变化的那一帧回写的是按旧视口算的窗口，探针随后按新视口钳制并
  notify，第二帧收敛。
- 展开窗口上方的组时内容会下移，随后的揭示把 active 滚入，不做锚定。
- 标签因 `cd` 换组而掉进折叠组不属于「被激活」，不展开。
- 事件路径的 2a0d1547 合同（reveal 不改写用户滚动位置）保留：
  `agent_sidebar_reveal_keeps_user_scroll_and_reveals_out_of_window` 仍通过。
- `detach_terminal_tab` 多了一个 `cx: &App` 参数（唯一调用点在 `windowing.rs`）。

## Validation

本机（2026-12-09），均未实机验收：

- `settings_navigation/ui_tests.rs`（修复前失败、修复后通过）：
  - 通知入口再点可见任务不跳；`tab_close_recent` 关当前标签回到窗口外标签
    后再点不跳（回退目标须是窗口外的：回退到列表顶部时旧基准恰好就是那个
    窗口，修复前也是绿的）。
  - resize 后基准与窗口同步；删除锚定（真实控件：滚到下方后关窗口上方的
    后台任务，同一任务位置不变）；锚点换算六步（窗口内 / 上方 / 下方、组空
    时组头在上方、折叠组的组头在上方）；手动折叠当前任务所在组后窗口不动、
    组不展开；切换侧栏模式后两种口径各自收敛。
  - 换到折叠组里的任务后自动展开并滚入视口，其它折叠组保持折叠。
- `windowing/notification_focus_tests.rs`：真实开窗路径走
  `focus_notification`，当前任务所在组被折叠后点通知同样展开。
- `workspace/tests.rs`：SSH 任务被激活时四层折叠位全清。
- 同域回归 702 过；`check_architecture` 0 ERROR；`file_line_budget` 通过。
- 测试夹具的三个陷阱：通用夹具开着设置页时分组列表不渲染，回写不发生；
  `apply_runtime_settings` 从运行时设置存储重载全局，空 HOME 下会把被测开关
  冲回出厂默认；`push_terminal_tab` 只推 `tabs` 不同步 `tab_meta`，切换判定
  读不到。

## Supersedes

None。修订 2a0d1547 留在代码注释里的「分组侧栏 reveal 不写回」合同。

## Revisit when

- 上游统一两种侧栏的滚动模型，或经典侧栏退役。
- GPUI 改变 canvas prepaint 回调的执行时机或约束。
- 侧栏引入滚动动画：回写的时机要与动画帧对齐。
- 用户要求标签换组、新建插入上方也保持内容不动（通用滚动锚定）。
- 用户要求折叠组内的任务被激活时不自动展开，或反过来要求任何揭示都展开。
