# Nebula UI 终局路线图

定案时间：2026-08-13。本文件是唯一的长期计划权威；阶段推进、闸门结果、
裁定变更都回写到这里。

## 当前迁移快照（2026-08-14）

当前 **完整迁移加权完成度约 65%**。这个数字按可验收能力计分，不按代码行数；
其中供应商设置、共享命令面板、文件树抽屉和窗口视效仍位于未提交工作区，不能
等同于已进入可发布基线。默认 UI 切换前的发布准备度低于功能完成度。

| 能力面 | 权重 | 已得 | 当前边界 |
|---|---:|---:|---|
| 架构与产品接入 | 15 | 15 | GPUI 已迁入 `nebula_app`，`nebula --gpui` 可独立运行 |
| 终端核心与会话 | 25 | 21 | ConPTY、网格、输入/选择/鼠标、IME 代码路径、多 tab 与 AI 会话已接入；分屏和最终人工验收未闭环 |
| 工作区与产品表面 | 20 | 12 | 侧栏、tab 拖拽、命令面板、文件树、设置 tab、标题栏/视效已有实现；分屏、SSH HOSTS、Git 抽屉与部分命令动作未接入 |
| 设置与业务工作流 | 20 | 11 | 纯键值设置和 Provider 编辑器已有实现；SSH、备份、按键编辑器、字体选择器仍缺 |
| 三闸门与默认切换 | 15 | 6 | G1/G3 有首轮结果；产品形态复测、G2 用户验收、默认入口切换均未完成 |
| 稳定期与收尾 | 5 | 0 | 默认切换、稳定期、脚手架移除和 P4 拆分尚未开始 |
| **合计** | **100** | **65** | **功能实现约 65%，尚不具备默认替换条件** |

### 当前已越过的里程碑

- GPUI 终端、ConPTY、CJK/Powerline 网格、多 tab、输入/选择/鼠标语义已进入
  产品代码；配置与旧壳共享同一事实源。
- 设置已成为内容区单例 tab；全部纯键值项可编辑，主题、配色、字号、背景、
  壁纸、透明度和系统深浅跟随已有 GPUI 路径。
- Provider 编辑器已复用共享业务 API；API Key 通过 Windows 原生凭据对话框
  写入，不进入可复制的 GPUI 文本框。
- 命令面板复用旧壳动作目录，文件树复用旧壳 `SidePanel` 模型；GPUI 只负责
  展示和事件适配。当前目录的复制与系统文件管理器打开动作已接线，并按活动
  tab 是否具有本地目录复用旧壳的可用性规则。
- 2026-12-07 分支回到上游 release 线（`feat/sidebar_tree_v266r`，合并目标
  v2.6.6 = 64d12021）：上游 release 线（`release/auto-2.6.x`）是改名前的
  `nebula_*` 树，与 main 分叉，设置页是 release 版实现；此前基于 main 的
  `feat/sidebar_tree_v266` 原地封存为 tag `v2.6.6-main-fork`。
  - 以 `v2.5.0-fork` 为基线合并 v2.6.6（21 个冲突文件），并重放 v261 线的功能
    增量：WSL 来宾自有路径的分组探测与 diff 浮层取数、侧栏统一列表末行裁切、
    来宾 pane「新建任务」继承身份与目录。main 独有的设置面背景（#1085）未带入。
  - 恢复 v2.5.0-fork 时期被 v2.4.0 旧版整文件覆盖掉的上游代码：
    `ssh_palette_rows` 重构（`shell_picker.rs` / `palette.rs` / `quick_jump.rs`）与
    `SshProfiles::search_texts`。
  - SSH：单飞门卫改挂 `connect_shell_serialized`（上游 `connect_shell` 绕过
    `authenticated_route` 且延后发布进池）；快路径改为先占 shell 通道，遵守
    release 线「单会话网关首个通道给用户 shell」的合同。
  - 经典列表的 TABS 卷帘折叠已随上游移除，`tabs_section_collapsed` 只属于分组树。
  - 验证（本机）：`cargo check --tests --locked` 与 `--features gpui-test-support`
    测试构建 0 error；fmt 0 差异；platform cfg 456/459；
    `check_architecture.py --base v2.6.6` 0 ERROR；`nebula-settings` 115 过、
    `nebula-terminal` 484 过；app 3225 条 = 3180 过 / 3 败 / 42 ignored，3 败均为
    本机环境项（并行 flaky 的 `git_completion_real_repository…` 单跑过、系统语言、
    钥匙串授权）。Windows 仅做了 `x86_64-pc-windows-msvc` 交叉类型检查。
  - 已推送：tag `v2.6.6-main-fork` 与分支 `feat/sidebar_tree_v266r` 到 origin。
  - 产物（2026-12-07，2a2224e8 clean）：`dist/Pebrel-v2.6.6-macos-x64.dmg`（46 MB，
    SHA256 `6b80b334497e8ea401e19e1bcb04d3375953e058bc0c18425761df900903e97e`）与
    散装 `dist/Pebrel.app`；挂载验收通过（最低系统 12.0、版本 2.6.6 build 1、
    codesign、`--version` 哈希与 HEAD 一致）。12-03 的 main 基线包保留为
    `dist/Pebrel-v2.6.6-macos-x64-main.dmg` / `dist/Pebrel-v2.6.6-main.app`。
  - 待办：实机验收未做（设置页、分组树 / 经典列表切换、SSH 首连只弹一次
    密码）；WSL 来宾路径（分组 chip、diff 取数、「新建任务」继承来宾目录）已于
    2026-12-08 由用户在真实 WSL 环境验收通过。`v2.5.0-fork` 时期的旧版覆盖嫌疑
    文件未逐一复核（`keyboard_bindings.rs` 及其测试、`launcher_menu/tests.rs`、
    `terminal/element.rs`）；`vcs_panel/list_model.rs` / `rows.rs` 已于 2026-12-08
    行级核对排除（相对 v2.6.6 的 fork 增删行集合与 main 线逐行一致，v261 增量
    与 diff 浮层提交组的新增行在 HEAD 全部存在）。
- 2026-12-08 两处调整（用户裁定；`feat/sidebar_tree_v266r`，已提交 f078ac94 /
  c4b50751）：
  - 侧栏：「当前任务」分区头钉在滚动列表上方、不随列表滚动（滚动后右侧
    +/⋯ 留在原位可点），与「最近任务」折叠时的钉底分区头同一做法；行模型
    删去 `SidebarRow::TabsSectionHeader`，滚动窗口 / thumb / 树线几何随之少
    一行，按下标取行的测试整体前移。
  - SSH 端口转发归属主机连接：同一目的地的全部任务（跨窗口）在「端口」弹窗
    看到同一份转发并可增删；创建转发的任务关闭后转发保留，该主机最后一个
    任务断开或关闭时随连接一起回收（挂在 `PaneLease` 使用计数上）；有转发的
    主机上任务不休眠。决策记录见
    `architecture/notes/nebula_app/ssh_session/2026-12-08-host-scoped-local-forwarding.md`
    （替代 2026-09-26 的 pane 归属决定）。
  - 验证（本机）：feature 版测试二进制（`--features gpui-test-support`）定向
    225 条全过（行模型 / 滚动 / 分区头钉顶、转发登记与弹窗共享）；全量并行
    （干净 HOME）3230 条 = 3184 过 / 4 败 / 42 ignored，4 败 = 12-07 的 3 个本机
    环境项 + 1 条按下标取行的旧断言（已改，重链接后过）；`cargo check
    --tests --locked` 0 error；fmt 0 差异；platform cfg 456/459；
    `check_architecture.py --base v2.6.6` 0 ERROR。
  - 待办：无。两处调整已随 12-08 的 release 二进制由用户实机验收通过。
- 2026-12-08 侧栏组置顶与整组拖动（用户裁定；同分支，已提交 f98e8332）：
  - 「项目/分支」组头可整组拖动换位：只有组头是把手，落点只在组的前后（指到
    组内任务上也只落组边界），拖动时画一条亮横线；本地组与同一 SSH 主机下的
    子组各在自己的容器内换位。
  - 组头计数右侧常驻置顶钮：点击整组浮到本段最上、再点回原位，多个置顶组
    后点的在上；提示与分支名共用行级 500ms 驻留时钟。跨区拖动按用户裁定：
    置顶区内拖保持置顶、拖出置顶区取消置顶、从未置顶区拖进置顶区变置顶。
  - 状态只在内存、不持久化（用户裁定，同折叠状态）。实现：`task_groups.rs`
    的 `GroupOrder` + 新模块 `task_groups/group_drag.rs`；上游 `render.rs`
    5 处行级插入（复用标签拖拽的全窗罩层与根节点续接 / 捕获释放）。决策
    记录：
    `architecture/notes/nebula_app/gpui_shell/workspace/2026-12-08-group-pin-and-manual-order.md`。
  - 验证（本机）：feature 版测试二进制定向 134 条全过（新增单测 6 条 + 真实
    控件 3 条：置顶钮位置与换序、置顶提示共享时钟、拖动落点与松手提交）；全量
    并行（干净 HOME）3239 条 = 3194 过 / 3 败 / 42 ignored，3 败即 12-07 的本机
    环境项；`cargo check --tests --locked` 0 error；fmt 0 差异；platform cfg
    456/459；`check_architecture.py --base v2.6.6` 0 ERROR。
  - 待办：列表溢出时拖动不会自动滚动，要先把目标组滚进来；
    `task_groups.rs` 已 1920 行，再加工要先按职责拆。
- 2026-12-08 产物（12:14，c4b50751 + 未提交的组置顶 / 拖动改动）：用户在
  release 二进制上实机验收通过上述三项后打包。`dist/Pebrel-v2.6.6-macos-x64.dmg`
  （46 MB，SHA256
  `f64ba544c3d9c61ebb2fc29b351ea66b735f8598fb75104dbd6ca249b05ecc44`）与散装
  `dist/Pebrel.app`；挂载验收通过（最低系统 12.0、版本 2.6.6 build 1、
  bundle id、x86_64、codesign、`--version` 输出 `Pebrel 2.6.6 (c4b50751)`），
  干净 detach。12-07 的包改名保留为 `dist/Pebrel-v2.6.6-macos-x64-2a2224e8.dmg`
  / `dist/Pebrel-v2.6.6-2a2224e8.app`。
- 2026-12-08 修复 SSH 连接不入池（同主机重复弹密码；同分支，已提交 968901e1）：
  - 现象：同一主机新建任务弹两次密码，启动恢复时每个任务各弹一次、最后再多
    一次——12-07 待办里的「SSH 首连只弹一次密码」实机验收未通过即此项。
  - 根因：上游 v2.6.6 的 `connect_shell` 只在 `allows_auxiliary_channels` 时把
    新连接发布进池，该标志由被 fork 快路径接管的 `open_shell_channel` 负责
    置位，快路径三条成功分支从未置位，用户 pane 建立的连接永不入池，后续
    任务与后台 exec 各自重新认证。不是合并冲突解错：`connect_shell` 与上游
    字节一致，漏在 fork 接管函数的返回值标志。
  - 修复：`fast_path::dispatch_on` 成功后置 `allows_auxiliary_channels = true`
    （三条成功分支的唯一汇合点）；单通道网关退路与委托上游的路径不变。决策
    记录：
    `architecture/notes/nebula_app/ssh_session/2026-12-08-fast-path-publishes-pooled-transport.md`。
  - 验证（本机）：新增 loopback 回归
    `fast_path_success_publishes_the_transport_for_later_panes`（修复前失败于
    标志位断言，修复后通过）；SSH 域定向 363 过 / 0 败；全量并行（干净 HOME）
    3240 条 = 3195 过 / 3 败 / 42 ignored，3 败即 12-07 的本机环境项（flaky 项
    单跑过）；`cargo check --tests --locked`（含 `--features gpui-test-support`）
    0 error；fmt 0 差异；platform cfg 456/459；
    `check_architecture.py --base v2.6.6` 0 ERROR；`nebula-settings` 115 过、
    `nebula_terminal` 484 过。
  - 待办：无。已由用户实机验收通过。
- 2026-12-08 产物（15:08，968901e1 clean）：`dist/Pebrel-v2.6.6-macos-x64.dmg`
  （48465322 B ≈ 46 MB，SHA256
  `a4b92e548a5f33c26290c5bc993ddb67b8c5123dba38f019c244ecb3f1c69c6a`）与散装
  `dist/Pebrel.app`；挂载验收通过（最低系统 12.0、版本 2.6.6 build 1、
  bundle id、两枚二进制 x86_64、codesign、`--version` 输出
  `Pebrel 2.6.6 (968901e1)` 与 HEAD 一致），干净 detach。未做进程存活验证；
  散装 `dist/Pebrel.app` 未被 `open` 启动。12:14 的包改名保留为
  `dist/Pebrel-v2.6.6-macos-x64-c4b50751.dmg` /
  `dist/Pebrel-v2.6.6-c4b50751.app`。分支已推送到 origin（968901e1 起）。
- 2026-12-09 关闭当前标签后回到上次访问的标签 + 设置项归位（用户裁定；同
  分支，已提交 6ad46504）：
  - 起因：用户报告关掉当前任务后激活的是相邻位置的任务，而不是上一次访问
    的那个。查证为上游行为：`finish_close_tab` 保下标（v2.6.6 与 upstream/main
    是同一段，blame 467c087dc / f1572c7f7），fork 没有改过这条链路，工作区也
    没有标签级 MRU（只有窗口级）。
  - 新增开关 `tab_close_recent`（默认关，已开会话即时生效；交互 → 标签与
    窗口，排在「新标签位置」之后）：开 = 关掉当前标签后回到上次访问的标签，
    关后台标签不动当前标签。访问次序复用上游 `TabMeta::sidebar_selected`
    （激活路径 `reveal_active_tab` 的打点），fork 分组树分支补上此前漏掉的
    打点。实现：fork 独占 `workspace/tab_recency.rs`；上游文件只有行级插入
    （`workspace.rs` 的 mod 声明 + `finish_close_tab` 两行、`tab_scroll.rs`
    一行）。决策记录：
    `architecture/notes/nebula_app/gpui_shell/workspace/2026-12-09-close-tab-returns-to-last-visited.md`。
  - 「AI Agent 侧边栏」开关从「外观 → 高级」挪到「交互 → 标签与窗口」，缩进
    挂在「标签栏位置」之下，仅选「左侧边栏」时显示；设置搜索关键词随之从
    appearance 词条移到 interaction 词条（中英，appearance 词条还原为上游
    原文），词条 id 未改。
  - 边界：访问记录不持久化（重启后第一次关闭回落相邻标签）；落点是休眠
    标签时显示休眠占位、不自动唤醒；runtime API / 托盘触发的聚焦不计入访问；
    标签拖出窗口后源窗口的落点仍走上游规则。
  - 验证（本机）：`nebula-settings` 117 过（新增往返 / 重置 2 条）；feature
    版测试二进制定向 31 条全过（单测 2 + 设置页 2 条真实控件 + 关闭落点 3 条
    真实控件 + 设置域与搜索回归）；变异验证——去掉分组分支的打点后分组树
    那条测试失败（落到 0 号），另两条不受影响；全量并行（干净 HOME）3247 条
    = 3202 过 / 3 败 / 42 ignored，3 败即既有本机环境项（flaky 项单跑过）；
    `cargo check --tests --locked` 0 error（默认与 `--features
    gpui-test-support` 两种配置）；fmt 0 差异；platform cfg 456/459；
    `check_architecture.py --base v2.6.6` 0 ERROR；i18n 合同 24 过、行数预算
    2 过、CI 镜像测试 18 过（新测试已入 nextest `theme-studio` 串行组）。
  - 待办：无。开关生效、设置页两行位置与缩进、切到「顶部」后收起、搜索
    落点已由用户实机验收通过（2026-12-09），随后要求打包并推送。
- 2026-12-09 产物（13:12，02d66600 clean）：`dist/Pebrel-v2.6.6-macos-x64.dmg`
  （48473094 B ≈ 46 MB，SHA256
  `c75e1ce94066de05af50a1bff32962fffa4e935e7936c7d2bbeaf6e7ca957a6f`）与散装
  `dist/Pebrel.app`；挂载验收通过（最低系统 12.0、版本 2.6.6 build 1、
  bundle id、两枚二进制 x86_64、codesign、`--version` 输出
  `Pebrel 2.6.6 (02d66600)` 与 HEAD 一致），干净 detach。未做进程存活验证；
  散装 `dist/Pebrel.app` 未被 `open` 启动。12-08 15:08 的包改名保留为
  `dist/Pebrel-v2.6.6-macos-x64-968901e1.dmg` /
  `dist/Pebrel-v2.6.6-968901e1.app`。分支已推送到 origin（6ad46504 起）。
- 2026-12-09 分组侧栏滚动基准回写、折叠组自动展开与删除锚定（用户裁定；同
  分支，已提交 c531de87 / 67ef0e1d / 750f6c04 / 1d87c0a8，未推送）：
  - 起因：用户报告 AI Agent 侧栏下点系统通知切到该任务后，再点侧栏里其他
    可见任务，列表跳动（「滚一下滚轮再点」不跳）。根因是 2a0d1547（11-06）
    取消分组侧栏事件路径写回之后，render 的揭示结果从未成为后续 reveal 的
    基准；pending 只由滚轮和拖 thumb 清除，激活后每帧都走揭示分支。
  - 实现（仅分组侧栏，经典侧栏不动）：render 在列表槽的 prepaint 里把本帧
    实际窗口起点回写 `tabs_scroll`（`sync_tabs_scroll_to`）；active 行不在行
    模型里时揭示退回钳制，不再回落到第 0 行；换到另一个标签时自动展开它的
    分组链（分区 → SSH 分区 → 主机 → 项目组，通知入口对「当前标签没变」的
    那次额外展开）；关闭与拖出两条删除路径接入滚动锚点。决策记录：
    `architecture/notes/nebula_app/gpui_shell/workspace/2026-12-09-grouped-sidebar-scroll-baseline.md`。
  - 核查结论（内存推演）：关后台标签使基准越过精确上限不跳；关当前标签后
    回退到窗口外的标签才跳（与通知入口同款）；切换 `ai_agent_sidebar` 的
    口径错位不是可见问题，不修。
  - 验证（本机）：新增 10 条回归（真实控件 5 + 真实开窗路径 1 + 状态级 4）
    修复前失败、修复后通过；侧栏 / 滚动 / 标签 / 通知同域回归 702 过；全量
    并行（干净 HOME）3257 条 = 3211 过 / 4 败 / 42 ignored，4 败均为本机已知项
    （系统语言、钥匙串授权、两个并行 flaky，后者单跑绿）；
    `check_architecture.py` 0 ERROR；行数预算 2 过；fmt 0 差异。
  - 待办：实机验收四条（在 20:16 的包上）——通知点击后点其他任务不跳；
    `tab_close_recent` 回到窗口外标签后点其他任务不跳；折叠组内任务被激活
    （含点它的通知）时自动展开并滚入；关闭或拖走窗口上方的任务后列表不上移。
    验收通过后再更新本条并推送。
- 2026-12-09 产物（20:16，1d87c0a8 clean）：`dist/Pebrel-v2.6.6-macos-x64.dmg`
  （48475360 B ≈ 46 MB，SHA256
  `a6626ef4f428f530601242be6da8081050a3dd457010b2909ee9610c056b197d`）与散装
  `dist/Pebrel.app`；挂载验收通过（挂载前 /Volumes 干净、最低系统 12.0、
  版本 2.6.6 build 1、bundle id `io.github.kuddev.pebrel`、两枚二进制
  x86_64、codesign（DMG 内与散装副本）、`--version` 输出
  `Pebrel 2.6.6 (1d87c0a8)` 与 HEAD 一致），干净 detach。未做进程存活验证；
  散装 `dist/Pebrel.app` 未被 `open` 启动。按用户要求直接覆盖 02d66600 的
  同名 DMG 与散装 APP（覆盖前核对散装 `--version` 为 02d66600），未改名保留；
  其它带后缀的历史包未动。未推送。

### 高难度剩余项（先独立设计和验收，不与零碎修改混做）

1. **分屏面板接线**：接入 `nebula-split` 会改变 tab/pane 所有权、关闭与 Drop
   语义、PTY Resize、焦点路由、拖拽落点和 AI hook 的 pane 定位。必须先定
   生命周期合同，再改 `workspace.rs` 与终端会话层。
2. **SSH 完整迁移**：共享 HostStore、SSH HOSTS 侧栏、设置 CRUD、置顶/隐藏/
   恢复、原生凭据输入、连接状态与错误恢复必须同一套语义；还要验证真实服务
   器、远端 hook、Resize 和避免外部 conhost 窗口。
3. **加密备份与远端同步**：本地导出/恢复和 Folder/WebDAV/S3/SFTP 四条路径
   涉及凭据、进度/取消、失败回滚、原子恢复与协议错误，且 SFTP 依赖 SSH
   主机模型稳定。
4. **三闸门与默认入口切换**：需在 `nebula --gpui` 产品形态重跑等网格性能、
   完成真实 IME/DPI/多屏人工验收、视觉对账和稳定期；通过后才能翻转默认入口
   并移除 `NEBULA_GPUI_SHELL` spike。

### 低风险剩余项（在高难度文件空闲时穿插）

- 同步路线图和验收清单；补齐已实现能力的针对性测试与离线构建检查。
- 字体选择器、命令面板中不改变 pane 生命周期的简单动作、设置页过期说明。
- 小型视觉/可访问性收尾；凡需修改 `workspace.rs` 或 `settings_pane.rs` 的任务，
  在分屏、SSH、备份工作进行时暂停，避免文件竞态。

## 终局形态（不可协商的三条）

1. **唯一产品、唯一代码库**：`nebula.exe`（`nebula_app`）。GPUI 最终作为
   `nebula_app` 体内的 UI 层接入——不是第二个产品 exe。`nebula_gpui` crate
   永远只是**实验场**：快速验证组件、交互与渲染方案；验证通过的模块**并入
   `nebula_app`**，产品代码不在实验场安家。
2. **网格渲染永远自有**：`nebula_terminal` 引擎 + 渲染合同
   （`render.rs` / `render/boxdraw.rs`）+ 终端 Element。终端内容只存在
   "单元格网格"一种形态，排版引擎（任何字体系统）无权移动网格字形。
   powerline、fastfetch、TUI 边框、CJK 对齐是**验收闸门**，不是愿望。
3. **回滚 = 代码保留 + git 历史**：旧 winit/OpenGL UI 保留在树上、保持可
   构建，直到闸门全过 + 稳定期结束；删除旧 UI 是迁移的最后一步。不设
   运行时开关、不留长期 feature flag 双路径。

## 三道闸门（任一否决即停在原地）

| 闸门 | 内容 | 验收方式 |
|---|---|---|
| G1 性能 | 大流量吞吐与滚动流畅度不低于旧渲染器既定比例（首测后定阈值） | `scripts/perf_baseline.ps1` 可重复测量，新旧同负载对比 |
| G2 IME | 中文输入全链路：预编辑、候选窗跟随光标、提交、退格 | 人工清单（用户亲手验收） |
| G3 视觉保真 | powerline 提示符、fastfetch（logo/色块/宽字符）、boxdraw 边框、CJK 对齐、光标形态 | 新旧并排截图对账 |

## 阶段

### P0 地基（已完成）

- workspace 合并（120859b）：crossfont 0.9 解除 links 冲突，单 lockfile。
- 渲染合同（73c584a、d049894）：viewport 合流 + 纯数据快照，引擎零框架类型。
- boxdraw 几何（5c6745d）：框线/块/Powerline 收归合同，字体无权染指。
- 终端 Element + 多 tab 工作区（5815b95、05ab821）：真 ConPTY 在 GPUI 内跑通。
- lib+bin 双形态与进程内拉起验证（f315edc）：双 UI 运行时同进程共存已证实。
- 注：2026-08-13 全库改写剔除联合作者尾注，本节哈希已同步为新值。

### P1 闸门建设（当前）

- **1a 性能基线**：`scripts/perf_baseline.ps1`（负载生成 + ConPTY 免焦点
  注入 `perf_inject.ps1` + 终端内自计时）。
  **首测 2026-08-13（50MB 混合负载：ANSI 256/真彩 + CJK + boxdraw +
  Powerline），release 构建，各 3 轮取中位**：

  | 壳 | 中位耗时 | 吞吐 | 内存 | 窗口 |
  |---|---|---|---|---|
  | winit-old | 21.1s | 2.4 MB/s | 118 MB | 1267x740 |
  | gpui-lab | 21.8s | 2.3 MB/s | 85 MB | 1095x729 |

  判读：吞吐差 3.6%（GPUI 窗口略小，按面积校正视为持平），内存省 28%。
  **G1 阈值定为：等网格下吞吐不低于旧壳的 90%——当前通过**。后续在等
  网格条件下复测一次收严。

  附带判明（判别实验 2026-08-13，两壳分别以 `openconsole=off`/缺侧载对
  复测）：无侧载 OpenConsole/conpty.dll 时走 in-box ConPTY（conhost），
  两壳同样慢 3~8 倍且抖动巨大（0.5~1.3 MB/s、单轮 38~94s、尾部可达
  分钟级，观感近似停摆）。这是 in-box host 自身行为，**不是引擎死锁**，
  引擎侧无从修复。运维硬规则：任何 nebula 系 exe 旁必须部署侧载对。
- **1b IME 清单**：产品形态人工清单已更新到
  `nebula_gpui/IME_CHECKLIST.md`；等待用户在 `nebula.exe --gpui` 亲手验收，
  实验场与双运行时 spike 的结果不计入 G2。
- **1c 视觉对账集**：`scripts/visual_parity.ps1`——固定样张（boxdraw 全家
  桶、块/浓度/象限、Powerline 分隔符、CJK 对齐标尺、256 色/真彩）注入
  两壳并截图（`.tmp_parity_<tag>.png`）。
  **首轮对账 2026-08-13：结构级持平**——框线闭合无缝、CJK 标尺逐列对
  齐、Powerline 三角在 GPUI 侧（boxdraw 几何）边缘更干净；`mixed/half/
  trans` 几行两壳同样偏怪（旧壳像素栅格化的既有观感，非回归）。
  待办：config 共享后做同主题对比；fastfetch 未安装（装上即可入集）；
  放大级笔画粗细对账。

### P2 终端体验齐平（裁定修订 2026-08-13：直接在产品内做）

用户裁定：实验场不再堆产品功能——`nebula_gpui` 只是验证场，验证过即进
`nebula_app`；P2 剩余项全部在 `nebula_app/src/gpui_shell/` 内继续。

- 选择/复制/鼠标语义 **✔（2026-08-13，1244f1a）**：鼠标模式上报（SGR/
  normal/UTF-8 扩展，`mouse_protocol.rs` 纯函数逐字对照旧壳 + 字节级单测；
  vim/htop 接管指针，Shift 旁路）、右键复制/粘贴（旧壳 Windows 惯例）、
  copy_on_select 抬手复制、Shift+点击扩展选区、Shift+PageUp/PageDown/
  Home/End 回滚翻页（仅主屏）。
- 分屏规则共享化 **✔（2026-08-13，9e21bc9）**：新共享 crate
  `nebula-split`（零依赖）——布局树、几何切割（floor+逐侧单元格钳制）、
  分隔条拖拽（关闭边距/预览钉边/整格量化提交）、方向聚焦（垂直漂移 4x
  惩罚），数学逐字对照旧壳 `split.rs`，12 个单测锁定。**GPUI 面板接线
  待办（在产品内做）**。
- config 共享化 **✔ 第一刀完成（2026-08-13，9e29331）**：新共享 crate
  `nebula-settings`（零依赖）承接 `nebula_settings.txt` 路径/键值语义与
  主题终端色表；按旧壳同序叠加（toml → 主题），字体/光标/copy_on_select
  均读运行时设置。同主题对账样张已验。剩余：toml 侧 font offset、
  cursor 反色语义、follow_system_theme、热重载。
- 剩余：滚动条（如旧壳有）、会话/SSH 逻辑共享化评估。

### P3 接入 `nebula_app`（GPUI 成为产品 UI 层）

- **✔ 第一刀（2026-08-13，791fdc8）：GPUI UI 层物理迁入产品**。
  `git mv` 保历史：终端栈（view/element/session/keymap/mouse_protocol/
  colors）、config 桥、workspace、theme/prelude 全部住进
  `nebula_app/src/gpui_shell/`；`gpui-shell` feature 自足（直接依赖
  gpui/gpui-component/-assets + nebula-settings + futures，fork 经根
  patch 表重定向），不再依赖 `nebula-gpui` crate。
  **`nebula --gpui` = GPUI 主窗形态**：主线程直接进 GPUI 消息循环，
  winit 完全不启动；已实跑验证（Nebula 主窗 + tabs + ConPTY 终端 +
  CJK + powerline，样张 `.tmp_parity_gpui-in-nebula.png`）。
  `nebula_gpui` 瘦身为组件 gallery（终端预览移除；theme/prelude 留
  注记副本），产品代码零残留。
- 剩余：GPUI 主窗成为默认 UI（三闸门在 `--gpui` 形态复测通过后切换）；
  分屏面板接线（消费 `nebula-split`）；产品面直接用组件库实现：设置
  **原生内嵌侧栏 pane**、启动器/命令面板、SSH 管理、标题栏/Acrylic
  对齐；`NEBULA_GPUI_SHELL` spike 移除。
- 三闸门在接入形态下复测（实验场数字不能替代产品形态数字）。

### P4 重构与收尾（GPUI 接入完成后）

- 旧 winit/OpenGL UI **不删除**（用户裁定 2026-08-13）：保留在树上、保持
  可构建，作为永久回滚锚点，只移出默认执行路径。
- crossfont **退场但不删除**：新 UI 路径不再使用它，代码与依赖随旧渲染
  器保留。
- `gpui-shell` 双运行时脚手架在 P3 主窗接管完成后移除（脚手架不属于
  "旧代码"范畴）。
- **大文件拆分分层**（必做，接入完成后统一做一次）：
  - `display/mod.rs`（10342 行）→ 按面拆：终端视图、布局、消息条、弹层等。
  - `display/settings.rs`（7264 行）→ 设置分组模块化。
  - `event.rs`（3178 行）/ `window_context.rs`（3100 行）→ 输入/窗口分层。
  - 拆分原则：先划模块边界再搬代码，行为零变化，每步独立 commit 可回退。

## 纪律（引用 `nebula_gpui/ARCHITECTURE.md`）

- 功能只写一次，进共享 crate；两壳都只写薄视图。
- 直接采用：GPUI 赢下某个面后就是该面的唯一实现。
- 引擎与渲染合同禁止出现 UI 框架类型（Cargo 依赖方向物理执行）。
- fork 只允许组件级小行为补丁，平台窗口层不碰。
