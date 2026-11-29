# WSL 来宾分组：分支 chip 的来宾探测与 diff 浮层的来宾取数站点

## Status

Accepted（实机 UI 验收待做，见 Validation）

## Context

WSL pane 停在来宾自有路径（`/home/…`）时宿主读不到它的文件系统。右侧
Git 面板的状态快照早已为此专设来宾执行路径（`side_panel::read_git_wsl`：
`wsl.exe -d <distro> --exec git -C <guest> …`），所以文件列表正常；但
另外两处没有对应的孪生（2026-11-28 用户报障）：

- 左侧分组链 `task_groups::resolve_project_group` 靠宿主 stat 链找 `.git`、
  读 `.git/HEAD` 取分支。来宾路径走到「宿主读不到，不探测 git 根，以自身
  成组」的 else 分支后仍调 `git_head_branch(Path::new("/home/u/proj"))`——
  这是宿主 `std::fs` 读 `C:\home\u\proj\.git\HEAD`，必然 `None`：没有分支
  chip，组键也停在 cwd 而非仓库根（同仓库子目录不并组）。
- diff 浮层的 `fetch::Site` 只有 `Local`（宿主 git）与 `Remote`（SSH exec）。
  WSL 快照不是 remote，行点击解析成 `Site::Local { root: "/home/u/proj" }`，
  `local_blocking` 用宿主 `git` 加 `current_dir("/home/u/proj")`。

`/mnt/<盘>/…` 挂载形态不受影响：`mounted_host_path` 折回宿主盘符后走宿主
git，与本地 tab 同组。

## Evidence

- Win32 把 `\home\u\proj` 当当前盘根相对路径：`cmd /c "cd /home/user/proj"`
  报「系统找不到指定的路径」，宿主 `git` 子进程在 spawn 即失败 →
  `run_git` 返 `None` → `Err(())` → 浮层 `Phase::Error`；未跟踪文件的
  `std::fs::read` 同理。
- 宿主 git 经 `\\wsl.localhost\` UNC 读来宾仓库依赖 9P 重定向，不保证可达
  （`shell_detect::wsl_unc_cwd` 的实测记录；`read_git_wsl` 的文档注释已
  据此否决过这条路）。
- `git status --porcelain=v2` 报的是 **cwd 相对**路径（子目录下输出
  `../src/a.rs`），所以 `git -C <来宾 cwd> diff -- <path>` 与快照同基准，
  不存在根相对错位。
- 来宾 `rev-parse --abbrev-ref HEAD --show-toplevel` 实测输出「分支在前、
  toplevel 在后」；`/tmp` 下非仓库 exit 128、stdout 为空。

## Decision

1. **分组门控**（`task_groups_wsl::guest_location`）：pane 属于某发行版
   （spawn 快照 `TerminalView::wsl_distro`）、cwd 是来宾绝对路径、且不是
   `/mnt/<盘>` 挂载，才算来宾位置。
2. **占位不重读**：`resolve_project_group` 命中来宾位置时只保证
   `project_group_cache[cwd]` 有占位（cwd 自身成组、无 chip）即返回，
   **不走**下面的宿主 `.git/HEAD` 重读——那会把探测到的分支每轮冲成
   `None`。
3. **来宾探测**（`probe_wsl_group_head`，挂 TitleChanged 沿，紧随
   `probe_ssh_group_head`）：每 `HEAD_PROBE_THROTTLE`（2s）窗口每 cwd 至多
   一条来宾 `rev-parse --abbrev-ref HEAD --show-toplevel`
   （`wsl_exec_command` + `run_git`，`PROBE_BUDGET`），在途去重按 cwd；
   落地经 `apply_wsl_probe` 写回 `project_group_cache[cwd] = { root:
   toplevel, branch }`，render 路径（`tab_group_info`）零改动——组键取仓库
   根（同仓库子目录并组）、chip 取分支。根缺席（不在仓库/失败）以 cwd 成组、
   无 chip，失败静默保持上次已知值。
4. **diff 站点**：`fetch::Site::Wsl { distro, root }`。`rows.rs` 的站点解析
   非 remote 时先问 `side_panel.git_location()`——它的判据（`followed_wsl`）
   与快照来源（`SidePanel::refresh` 的 `read_git_wsl`）同源，不会错配；
   `OverlayTarget.remote` 保持 `false`（快照仍取自 `side_panel`）。
   `wsl_blocking` 镜像 `read_git_wsl`/合并编辑器 `git_command` 的命令形态：
   `git -C <来宾 cwd> --no-optional-locks diff --no-color --no-ext-diff
   --no-textconv [--cached|HEAD] -- <path>`；未跟踪文件与远端同款
   `head -c N -- <root>/<path>`，截断判定与远端共用 `untracked_from_capped`。
5. 测试环境（`cfg(test)`）不发起 `wsl.exe`（发行版有无、是否已启动随机器
   而异）：探测只置位节流/在途，落地由测试直接注入 `rev-parse` 输出；
   取数按「来宾不可用」收 `Err`——与 `remote_exec` 的测试合同一致。

## Rejected alternatives

- 宿主 git 经 UNC 读来宾仓库：9P 不保证可达，且触发 dubious ownership；
  `read_git_wsl` 已否决，不再分叉。
- 像 SSH 探测那样拆成两条单目的 `rev-parse`：SSH 是因为远端 shell 包装
  不可靠才这么做；`wsl.exe --exec` 参数逐个独立送达、没有 shell，一条合并
  命令省一半 `wsl.exe` 往返，解析改按形状、不按次序。
- 复用 Git 面板快照里的分支做 chip：面板状态机绑定「抽屉开 + Git 视图 +
  聚焦 root」，chip 常驻且覆盖所有组（与 2026-11-01 note 同一否决理由）。
- 把 WSL 归入 `Site::Remote`：远端通道按 SSH destination 走 exec，WSL 没有
  destination；且 `remote` 标记会把浮层快照源切到 `remote_git`。
- 在 `SidePanel` 上暴露 `followed_wsl` 字段供测试注入：字段保持私有，走
  `#[cfg(test)] test_follow_wsl` 测试缝（与 `remote_git::test_bind` 同款）。

## Consequences

- chip 在一次 `wsl.exe` 往返后出现（发行版已在运行，约百毫秒级）；来宾里
  `git checkout` 后 chip 延迟 = 节流窗 + 往返（≤2s + RTT）。
- 提示符连续触发时每个 cwd 每 2s 至多一条 `rev-parse`；`probed_at` 随不同
  cwd 线性增长（与 SSH `SshGroupHeads::probed_at` 同语义）。
- 两个发行版上的同一路径并成一组（既有「cwd 为键」形态已如此，不恶化）；
  裸仓库（`--show-toplevel` 失败）没有 chip。
- diff 浮层多一个站点枚举值；`fetch.rs` 的 `spawn` 把 `Wsl` 与 `Local` 同走
  `background_spawn`。

## Validation

- 单测/集成（均 red 验证过）：`fetch_tests::wsl_args_run_git_inside_the_
  guest_after_the_exec_boundary`；`diff_overlay::tests::wsl_snapshot_file_rows_
  resolve_to_the_guest_site`（修前解析出 `Site::Local`）；`task_groups_wsl::
  tests::{only_guest_native_wsl_locations_need_a_guest_probe,
  guest_probe_lands_the_repo_root_and_branch}`；`task_groups_wsl::ui_tests::
  wsl_guest_panes_get_their_branch_chip_from_the_guest_probe`（修前第二个提示符
  把探测分支冲成 `-`）。
- 本机 `debian` 发行版实跑与代码逐字相同的四条命令行：探测两行、unified
  diff、`head -c` 全文、非仓库 exit 128。
- `cargo fmt --all -- --check` 0 diff；`scripts/check_architecture.py` 通过；
  非测试构建通过（`cfg(not(test))` 的真实路径可编译）；全量 3278 过 / 7 失败，
  7 条经 stash 对照全部为基线存量（语言标签、横幅几何、键位复制、UNC 工作
  目录、ConPTY 键盘、SFTP 传输 ×2）。
- **待做**：隔离实例（`PEBREL_CONFIG_DIR`）开 WSL tab 进 `/home/…` 仓库，人工
  确认组头 chip 与 diff 浮层渲染。

## Supersedes

None（与 2026-11-01 SSH 探测 note 互补：同一「宿主/远端都读不到 → 在数据
所在的那一侧探测」模式，换了执行通道）。

## Revisit when

- shell 集成开始为 WSL 上报 `pebrel_git_root`（例如经 `WSLENV` 送入）：
  探测退为集成失守时的兜底，同 SSH 的分工。
- 9P/UNC 在目标机器上可靠可达：diff 可改走宿主 git + UNC，省掉 `wsl.exe`
  往返（分支探测仍以集成为先）。
- 需要按发行版隔离组键（两发行版同路径并组成为实际问题时）。
