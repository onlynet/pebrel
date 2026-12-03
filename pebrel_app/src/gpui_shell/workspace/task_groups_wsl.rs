//! WSL 来宾分组：来宾自有路径（`/home/…`）的仓库根与分支由来宾 `rev-parse` 探测。
//!
//! 本地分组链（[`super::task_groups::NebulaWorkspace::resolve_project_group`]）靠
//! 宿主 stat 链找 `.git`、读 `.git/HEAD` 取分支；WSL 来宾自有路径宿主读不到，
//! 那条链在这里断——`/mnt/<盘>` 挂载形态已折回宿主盘
//! （[`crate::platform::host_paths::mounted_host_path`]）走原链与本地 tab 同组，
//! 只剩来宾自有路径需要来宾探测。与 SSH pane 的 `probe_ssh_group_head` 同一
//! 模式：TitleChanged 沿节流发起，结果按 cwd 落进
//! `NebulaWorkspace::project_group_cache`，render 路径零改动——组键取仓库根
//! （同仓库子目录并组）、chip 取分支。
//!
//! 不走宿主 git + UNC：`\\wsl.localhost\…` 依赖 9P 重定向，不保证可达
//! （[`crate::shell_detect::wsl_unc_cwd`]）；来宾里的 git 什么都不缺，命令形态与
//! 快照 `read_git_wsl`、合并编辑器 `git_command` 同款。
use super::remote_git::HEAD_PROBE_THROTTLE;
#[cfg(not(test))]
use super::remote_git::PROBE_BUDGET;
use super::task_groups::LocalProject;
use super::*;
use crate::shell_detect::WslCwd;
use std::time::Instant;

/// 来宾自有路径上的 WSL pane 位置：pane 属于某发行版（spawn 快照）、cwd 是来宾
/// 绝对路径、且不是 `/mnt/<盘>` 挂载——挂载形态折回宿主盘走宿主探测，与本地
/// tab 同组。`None` = 不需要来宾探测。
pub(super) fn guest_location(distro: Option<&str>, cwd: &str) -> Option<WslCwd> {
    let distro = distro?;
    let cwd = cwd.trim();
    if crate::platform::host_paths::mounted_host_path(cwd).is_some() {
        return None;
    }
    let guest = crate::shell_detect::wsl_guest_cwd(cwd)?;
    Some(WslCwd { distro: distro.to_owned(), guest: guest.to_owned() })
}

/// 单条 `rev-parse --abbrev-ref HEAD --show-toplevel` 的 stdout →（根，分支）。
/// 与 SSH 探测的「两条单目的命令」不同：来宾通道没有远端 shell 的引号/包装
/// 不确定性（`wsl.exe --exec` 参数逐个独立送达），一条命令一次 `wsl.exe` 往返
/// 就够；两字段仍按形状识别、次序不假设——根是首个 `/` 开头的行，分支是首个
/// 非 `/` 开头的行（detached 为 `HEAD`，与宿主 `git_head_branch` 同口径）。
fn probe_identity(stdout: &str) -> (Option<String>, Option<String>) {
    let (mut root, mut branch) = (None, None);
    for line in stdout.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if line.starts_with('/') {
            root.get_or_insert_with(|| line.to_owned());
        } else {
            branch.get_or_insert_with(|| line.to_owned());
        }
    }
    (root, branch)
}

/// 探测输出 → 项目身份。根缺席即视为不在仓库：以 cwd 自身成组、无 chip——
/// 来宾的 `.git/HEAD` 宿主读不到，不能像本地链那样回落到宿主重读。
pub(super) fn guest_probe_entry(cwd: &str, stdout: &str) -> LocalProject {
    let (root, branch) = probe_identity(stdout);
    match root {
        Some(root) => LocalProject { root: root.into(), branch: branch.map(SharedString::from) },
        None => LocalProject { root: cwd.trim().into(), branch: None },
    }
}

/// 来宾探测的节流/在途簿记（键 = 发出探测时的 cwd），与 SSH 组头的
/// `SshGroupHeads` 同款：每 [`HEAD_PROBE_THROTTLE`] 窗口至多一条 `rev-parse`，
/// 在途去重防慢机器上同 cwd 重入。
#[derive(Default)]
pub(super) struct GuestProbes {
    in_flight: std::collections::HashSet<String>,
    probed_at: HashMap<String, Instant>,
}

/// 来宾里的 `rev-parse`：`wsl.exe -d <distro> --exec git -C <cwd> --no-optional-locks
/// rev-parse --abbrev-ref HEAD --show-toplevel`，经 `run_git`（隐藏控制台、
/// [`PROBE_BUDGET`] 预算、失败日志）。不在仓库时 git 非零退出 → `None`。
#[cfg(not(test))]
fn rev_parse(located: &WslCwd) -> Option<String> {
    let args = ["rev-parse", "--abbrev-ref", "HEAD", "--show-toplevel"];
    let mut cmd = crate::shell_detect::wsl_exec_command(&located.distro, None);
    cmd.args(["git", "-C", located.guest.as_str(), "--no-optional-locks"]).args(args);
    crate::display::side_panel::run_git(
        cmd,
        &args,
        &format!("{}:{}", located.distro, located.guest),
        Some(PROBE_BUDGET),
    )
}

impl NebulaWorkspace {
    /// 事件路径（TitleChanged）：来宾自有路径上的 WSL pane 的仓库根/分支探测。
    /// `resolve_project_group` 已按 cwd 放好占位（自身成组、无 chip），这里只在
    /// 节流窗外发一条来宾 `rev-parse`，落地经 [`Self::apply_wsl_probe`]。每个
    /// 提示符起一次 `wsl.exe` 不可接受，所以沿用 SSH 组头的节流窗。测试环境
    /// 不发起 `wsl.exe`（发行版有无随机器而异），只置位节流/在途——与
    /// `probe_ssh_group_head` 同一取舍。
    pub(super) fn probe_wsl_group_head(
        &mut self,
        view: &gpui::Entity<TerminalView>,
        cx: &mut Context<'_, Self>,
    ) {
        // 缓存键与 `resolve_project_group`/`tab_group_info` 同一个原始 cwd 串；
        // 命令里的 `-C` 用已 trim 的来宾路径。
        let (located, cwd) = {
            let view = view.read(cx);
            let Some(located) = guest_location(view.wsl_distro(), view.cwd.as_str()) else {
                return;
            };
            (located, view.cwd.as_str().to_owned())
        };
        let now = Instant::now();
        let probes = &mut self.wsl_group_probes;
        if probes.in_flight.contains(&cwd)
            || probes
                .probed_at
                .get(&cwd)
                .is_some_and(|at| now.duration_since(*at) < HEAD_PROBE_THROTTLE)
        {
            return;
        }
        probes.in_flight.insert(cwd.clone());
        probes.probed_at.insert(cwd.clone(), now);
        #[cfg(not(test))]
        {
            cx.spawn(async move |this, cx| {
                let stdout = cx.background_spawn(async move { rev_parse(&located) }).await;
                let _ = this.update(cx, |workspace, cx| match stdout {
                    Some(stdout) => workspace.apply_wsl_probe(&cwd, &stdout, cx),
                    // 失败（不在仓库/超时）静默：占位或上次已知值继续生效。
                    None => {
                        workspace.wsl_group_probes.in_flight.remove(&cwd);
                    },
                });
            })
            .detach();
        }
        #[cfg(test)]
        let _ = located;
    }

    /// 探测落地：按发出时的 cwd 写回 `project_group_cache`，下一帧 render 自然
    /// 重算组键与 chip。
    pub(super) fn apply_wsl_probe(&mut self, cwd: &str, stdout: &str, cx: &mut Context<'_, Self>) {
        self.wsl_group_probes.in_flight.remove(cwd);
        self.project_group_cache.insert(cwd.to_owned(), guest_probe_entry(cwd, stdout));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn located(distro: &str, guest: &str) -> WslCwd {
        WslCwd { distro: distro.into(), guest: guest.into() }
    }

    /// 来宾自有路径上的 WSL pane 才需要来宾探测：pane 属于某发行版、cwd 是
    /// 来宾绝对路径、且不是 `/mnt/<盘>` 挂载（挂载形态折回宿主盘走宿主探测，
    /// 与本地 tab 同组）。非 WSL pane 的 `/home/…`（宿主上真有这目录的情形）
    /// 保持宿主探测不变。
    #[test]
    fn only_guest_native_wsl_locations_need_a_guest_probe() {
        let debian = Some("debian");
        assert_eq!(
            guest_location(debian, "/home/user/proj"),
            Some(located("debian", "/home/user/proj"))
        );
        assert_eq!(
            guest_location(debian, " /home/user/proj "),
            Some(located("debian", "/home/user/proj")),
            "cwd is trimmed like every other pane-cwd reader"
        );
        assert_eq!(
            guest_location(debian, "/mnt/d/gopath/src/pebrel"),
            None,
            "automount folds to the host drive and keeps the host probe"
        );
        assert_eq!(
            guest_location(debian, r"D:\gopath\src\pebrel"),
            None,
            "host paths are not guest paths"
        );
        assert_eq!(
            guest_location(None, "/home/user/proj"),
            None,
            "a non-WSL pane keeps the host probe"
        );
        assert_eq!(guest_location(debian, "relative/junk"), None);
    }

    /// 来宾探测落地：`rev-parse --abbrev-ref HEAD --show-toplevel` 的两行 → 组键
    /// 取仓库根（同仓库子目录并组）、chip 取分支；detached 的 `HEAD` 与宿主
    /// `git_head_branch` 同口径保留；不在仓库（stdout 为空，fatal 走 stderr）→
    /// 以 cwd 自身成组、无 chip；分支槽出现路径形态一律不信。
    #[test]
    fn guest_probe_lands_the_repo_root_and_branch() {
        assert_eq!(
            guest_probe_entry("/home/u/proj/src", "feat/x\n/home/u/proj\n"),
            LocalProject { root: "/home/u/proj".into(), branch: Some("feat/x".into()) }
        );
        // 输出次序不假设：toplevel 在前也认。
        assert_eq!(
            guest_probe_entry("/home/u/proj", "/home/u/proj\nmain\n").branch.as_deref(),
            Some("main")
        );
        assert_eq!(
            guest_probe_entry("/home/u/proj", "HEAD\n/home/u/proj\n").branch.as_deref(),
            Some("HEAD"),
            "detached keeps the same wording as the host .git/HEAD reader"
        );
        assert_eq!(
            guest_probe_entry("/home/u/plain", ""),
            LocalProject { root: "/home/u/plain".into(), branch: None }
        );
        assert_eq!(
            guest_probe_entry("/home/u/proj", "/home/u/proj\n/home/u/proj\n"),
            LocalProject { root: "/home/u/proj".into(), branch: None },
            "a path-shaped branch line is not trusted"
        );
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod ui_tests {
    use super::super::task_groups::SidebarRow;
    use super::*;
    use crate::gpui_shell::terminal::view::TerminalLaunch;
    use gpui::TestAppContext;
    use std::path::Path;

    /// 来宾 pane：启动指向一个绝不存在的程序（不起任何 shell、不查 PATH），
    /// 再按 `wsl.exe -d debian` 的启动参数挂上执行上下文——`wsl_launch_distro`
    /// 只解析显式 `-d`，不查注册表，测试在任何机器上都确定。
    fn wsl_pane(
        workspace: &mut NebulaWorkspace,
        cwd: &str,
        missing: &Path,
        window: &mut Window,
        cx: &mut Context<'_, NebulaWorkspace>,
    ) -> TerminalPane {
        let pane = workspace.new_pane(
            (80, 24),
            TerminalLaunch::Local {
                cwd: None,
                shell: Some(pebrel_terminal::tty::Shell::new(
                    missing.to_string_lossy().into_owned(),
                    vec![],
                )),
                shell_name: None,
            },
            None,
            window,
            cx,
        );
        pane.view.update(cx, |view, _| {
            view.exec_context = Some(crate::runtime_exec::PaneExecContext::from_pty_options(
                &pebrel_terminal::tty::Options {
                    shell: Some(pebrel_terminal::tty::Shell::new(
                        "wsl.exe".into(),
                        vec!["-d".into(), "debian".into()],
                    )),
                    ..Default::default()
                },
            ));
            view.cwd = cwd.into();
        });
        pane
    }

    fn push_terminal_tab(workspace: &mut NebulaWorkspace, panes: Vec<TerminalPane>) {
        let focused = panes[0].id;
        workspace.tabs.push(WorkspaceTab::Terminal {
            panes,
            tree: SplitTree::leaf(focused),
            focused,
            zoomed: false,
            broadcast: false,
        });
    }

    /// 侧栏行摘要：组头带键、tab 数与分支 chip（无 chip 为 `-`），其余行略去。
    fn groups(workspace: &NebulaWorkspace, cx: &App) -> Vec<String> {
        workspace
            .sidebar_list_rows(cx)
            .iter()
            .filter_map(|row| match row {
                SidebarRow::GroupHeader { key, tabs, branch, .. } => {
                    Some(format!("group {key} {tabs} {}", branch.as_deref().unwrap_or("-")))
                },
                _ => None,
            })
            .collect()
    }

    /// 来宾 pane 的分支 chip 只能来自来宾探测：宿主读不到 `/home/…/.git/HEAD`，
    /// 首帧以 cwd 自身成组、无 chip；探测落地后组键取仓库根、chip 取分支；
    /// 下一个提示符再走 `resolve_project_group` 不得把探测到的分支冲掉（修前
    /// 「已有条目 → 宿主重读 .git/HEAD」每轮都把它写成 `None`）；同仓库另一
    /// 子目录的 pane 探测到同一个根后并组。测试环境不发起 `wsl.exe`，直接注入
    /// `rev-parse` 输出（与 `probe_ssh_group_head` 同一取舍）。
    #[gpui::test]
    fn wsl_guest_panes_get_their_branch_chip_from_the_guest_probe(cx: &mut TestAppContext) {
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("pebrel-test-missing-shell");
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::gpui_shell::init(cx, Default::default());
            windowing::initialize(cx, crate::runtime_api::RuntimeHub::new());
        });
        let mut workspace = None;
        let (_, _window) = cx.add_window_view(|window, cx| {
            let entity = cx.new(|cx| {
                let mut workspace = NebulaWorkspace::new(
                    window,
                    None,
                    None,
                    1,
                    crate::runtime_api::RuntimeHub::new(),
                    windowing::WorkspaceStartup::Empty,
                    windowing::WindowRole::Regular,
                    cx,
                );
                let src = wsl_pane(&mut workspace, "/home/u/proj/src", &missing, window, cx);
                let src_view = src.view.clone();
                push_terminal_tab(&mut workspace, vec![src]);
                workspace.resolve_project_group(&src_view, cx);
                assert_eq!(
                    groups(&workspace, cx),
                    vec!["group /home/u/proj/src 1 -".to_owned()],
                    "before the probe lands the pane groups by its own cwd without a chip"
                );
                workspace.apply_wsl_probe("/home/u/proj/src", "feat/x\n/home/u/proj\n", cx);
                assert_eq!(
                    groups(&workspace, cx),
                    vec!["group /home/u/proj 1 feat/x".to_owned()],
                    "the probe moves the group key to the repo root and lights the chip"
                );
                workspace.resolve_project_group(&src_view, cx);
                assert_eq!(
                    groups(&workspace, cx),
                    vec!["group /home/u/proj 1 feat/x".to_owned()],
                    "a later prompt must not clobber the probed branch with a host .git/HEAD read"
                );
                let lib = wsl_pane(&mut workspace, "/home/u/proj/lib", &missing, window, cx);
                let lib_view = lib.view.clone();
                push_terminal_tab(&mut workspace, vec![lib]);
                workspace.resolve_project_group(&lib_view, cx);
                assert_eq!(
                    groups(&workspace, cx),
                    vec![
                        "group /home/u/proj 1 feat/x".to_owned(),
                        "group /home/u/proj/lib 1 -".to_owned()
                    ],
                    "a sibling directory waits for its own probe and groups by its cwd meanwhile"
                );
                workspace.apply_wsl_probe("/home/u/proj/lib", "feat/x\n/home/u/proj\n", cx);
                assert_eq!(
                    groups(&workspace, cx),
                    vec!["group /home/u/proj 2 feat/x".to_owned()],
                    "same repo root from both cwds merges into one group"
                );
                workspace
            });
            workspace = Some(entity.clone());
            gpui_component::Root::new(entity, window, cx)
        });
        workspace.unwrap();
    }
}
