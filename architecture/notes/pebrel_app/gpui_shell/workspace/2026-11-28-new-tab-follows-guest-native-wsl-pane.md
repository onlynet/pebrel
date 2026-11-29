# 新建任务从 WSL 来宾自有路径的 pane 继承来宾身份与目录

## Status

Accepted

## Context

「复制标签」从 WSL pane 复制时按 pane 自己的启动身份重建（`duplicate_tab`：
`view.session_launch` + `view.cwd`），所以天然落在同一发行版、同一目录。
「新建任务」（`add_terminal` → `new_tab_from_focused`）却按
[`CopyKind::NewTab`] 的既定语义「跟随设置里的默认 shell」：来宾 cwd 只在默认
shell 恰好也是同发行版同用户的 WSL 启动时经 `--cd` 带过去（2026-09-28
`wsl-spawn-distro-snapshot` note 的规则）。

2026-11-28 报障：默认 shell 是 pwsh、聚焦 pane 停在 `/home/dev/project` 时，
新建任务开出的是**无 cwd 的 pwsh tab**，落在宿主 home——`/home/…` 折不出宿主
目录，`PaneOrigin::host_cwd` 为 `None`，而 `NewTab` 分支在没有来宾继承时返回
`(launch, origin.host_cwd)`。

## Evidence

- 既有测试 `copies_follow_the_guest_only_into_the_same_guest` 只覆盖
  `host_cwd: Some(…)` 的合同（pwsh 默认 × Ubuntu 来宾 → 保持 pwsh、拿宿主
  cwd）；`host_cwd: None` 这一格无测试、无设计。
- `session.json` 里复制出来的布局启动是
  `["--cd", "/home/dev/project/mini-game/Game2048Lite", "-d", "debian"]`，
  证明复制链在该场景下工作正常。
- SSH 聚焦时 `add_terminal` 无条件继承主机与远端 cwd（用户 10-13 裁定）；
  AI 会话分叉（`agents.rs`）对 WSL 已按 `CopyKind::Duplicate` 继承。普通新建
  任务是三者里唯一漏网的。

## Decision

`new_tab_from_focused` 增加一条门：聚焦 pane 是 WSL 来宾（`origin.guest.is_some()`）、
宿主看不到其目录（`origin.host_cwd.is_none()`）、且 pane 自身启动是 WSL 程序
（`wsl_program_args(&view.session_launch)`）时，改走
`copy_launch(view.session_launch, CopyKind::Duplicate, origin)`——同发行版
（pin 住）、同用户才带 `--cd <来宾 cwd>`，与复制标签、AI 会话分叉同一口径。

其余情形不变：`/mnt/<盘>` 能折回宿主目录，仍按默认 shell 开在宿主目录；默认
shell 本就是同发行版 WSL 的，仍走原 `NewTab` 的 `same_guest` 继承；pane 启动
不是 WSL 程序（PTY 默认 `shell=wsl` 的 `Default` 身份）时也保持原语义——那条
路本就靠默认 shell 识别。

## Rejected alternatives

- 让所有 WSL pane 的新建任务都继承来宾（含 `/mnt/<盘>`）：宿主 shell 进得去
  `/mnt/<盘>` 对应的宿主目录，没必要强行开来宾；也违背「新 tab 跟随默认
  shell」的既有合同与测试。
- 改 `copy_launch` 的 `NewTab` 分支：它拿不到 pane 自己的启动身份，要么扩签名
  要么在调用方选身份——选身份本来就是调用方的职责。
- 在 `add_terminal` 里像 SSH 那样单列一个 WSL 分支：SSH 分支绕过 `copy_launch`
  是因为远端 POSIX cwd 在宿主侧必假；WSL 的 `copy_launch` 已经会做发行版/用户
  比对与 `--cd` 编码，复用它更少一套路径。

## Consequences

默认 shell 是宿主 shell 的用户，从 `/home/…` 的 WSL pane 新建任务会得到同一
发行版的新 pane 而不是默认 shell——与复制标签一致，但与「新 tab 用默认
shell」的直觉不同；设置页「启动目录」仍优先于它（`add_terminal` 的既有顺序）。
pane 的 cwd 尚未上报（首提示符前）时 `--cd` 带不上，新 pane 落在发行版 home
（与复制标签相同）。

## Validation

`tab_duplication/layout_tests.rs::new_tab_from_a_guest_native_wsl_pane_inherits_the_guest_directory`
（隔离子进程，基准设置 + `shell_id=pwsh`，走真实 `add_terminal` 入口；修前
新 tab 是带 shell-integration 参数的 pwsh，red 验证过）。`tab_duplication`
全部既有测试不变。

## Supersedes

None（收窄 2026-09-28 `wsl-spawn-distro-snapshot` note 里「否则拿宿主可见
cwd」在新 tab 上的适用范围：宿主不可见时改为继承来宾身份）。

## Revisit when

pane 能上报来宾身份与 cwd 的更早时机（首提示符前也能带 `--cd`），或设置页
提供「新建任务是否跟随聚焦任务的 shell」之类的显式开关。
