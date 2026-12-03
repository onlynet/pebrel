//! diff 取数：本地与 WSL 来宾走后台线程（来宾经 `wsl.exe --exec` 进发行版），
//! 远端走 SSH exec 通道（remote_call 桥回 GPUI 执行器，与远端 Git 面板同一
//! 模式）。命令语义与 runtime_api::git 的 diff 对齐（--no-ext-diff --no-textconv
//! --no-color），但独立实现——上游文件不动（防合并冲突，设计文档 §3）。
use super::*;
use crate::ai_hook::remote::quote;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 单文件 diff 的时间预算（本地子进程；远端同值）。
pub(super) const DIFF_BUDGET: Duration = Duration::from_secs(15);
/// 未跟踪文件全文读取上限（字节）。
const UNTRACKED_BYTES: usize = 256 * 1024;
/// 未跟踪/降级原文显示行数上限。
pub(super) const DISPLAY_LINES: usize = 2000;

#[derive(Clone, PartialEq, Debug)]
pub(in crate::gpui_shell::workspace) enum Site {
    Local { root: PathBuf },
    Wsl { distro: String, root: String },
    Remote { destination: String, root: String },
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::gpui_shell::workspace) enum Semantics {
    Unstaged,
    Staged,
    Untracked,
    ConflictVsHead,
}

/// 与 Site/Semantics 同级可见：apply_fetch_result（pub(in workspace)）签名
/// 里出现，不能比函数更窄（否则私有类型泄漏进公共接口）。
pub(in crate::gpui_shell::workspace) enum Fetched {
    Patch(crate::native_result_model::diff::Patch),
    /// 解析失败/超限的降级：原文按行显示（不白屏）。
    Raw {
        lines: Vec<String>,
        truncated: bool,
    },
    Untracked {
        lines: Vec<String>,
        truncated: bool,
    },
    Binary,
}

impl std::fmt::Debug for Fetched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            // 行数/增删计数入 Debug：测试用 Debug 区分 staged 与 unstaged
            // 两种 Patch，只打印 "Patch" 会把它们判等。
            Self::Patch(patch) => write!(
                f,
                "Patch(files={}, added={}, deleted={})",
                patch.files.len(),
                patch.files.iter().map(|file| file.added).sum::<usize>(),
                patch.files.iter().map(|file| file.deleted).sum::<usize>(),
            ),
            Self::Raw { lines, truncated } => write!(f, "Raw({}, {})", lines.len(), truncated),
            Self::Untracked { lines, truncated } => {
                write!(f, "Untracked({}, {})", lines.len(), truncated)
            },
            Self::Binary => f.write_str("Binary"),
        }
    }
}

/// 远端命令拼装：路径一律经 ai_hook::remote::quote 单引号包裹（与远端
/// Git 面板同一转义规则，空格、`$` 都安全到达远端 shell）；
/// `--no-optional-locks` 与本地孪生（local_blocking）同款——后台读操作
/// 不落 index.lock。未跟踪文件
/// 不走 git diff——捕获层对非零退出直接丢 stdout，而
/// `git diff --no-index` 有差异时退出码为 1，改用 `head -c` 按字节上限
/// 直读全文。远端通道的工作目录是远端 HOME 而非仓库根，路径必须与根
/// 拼成绝对形态（document_target 同款字符串拼接，不经 PathBuf 本地化）。
pub(super) fn remote_command(site: &Site, path: &str, semantics: Semantics) -> String {
    let Site::Remote { root, .. } = site else { unreachable!("remote_command on local site") };
    if semantics == Semantics::Untracked {
        return format!("head -c {UNTRACKED_BYTES} -- {}", quote(&format!("{root}/{path}")));
    }
    let mut cmd = format!(
        "git -C {} --no-optional-locks diff --no-color --no-ext-diff --no-textconv",
        quote(root)
    );
    if semantics == Semantics::Staged {
        cmd.push_str(" --cached");
    } else if semantics == Semantics::ConflictVsHead {
        cmd.push_str(" HEAD");
    }
    cmd.push_str(" -- ");
    cmd.push_str(&quote(path));
    cmd
}

/// 远端结果桥：生产路径经 remote_call 上网络 runtime 跑远端命令捕获
/// （`None` = runtime 起不来，调用方按「连接不可用」处理）。测试环境不
/// 发起远端命令——完成的 tokio 任务会从工作线程唤醒 GPUI 确定性测试
/// 调度器（probe_ssh_group_head 同款取舍），返回 None 走同一错误合同。
#[cfg(not(test))]
async fn remote_exec(destination: &str, command: &str) -> Option<Result<String, ()>> {
    let destination = destination.to_owned();
    let command = command.to_owned();
    // 模块现挂 vcs_panel/diff_overlay 下：remote_files 经 `use super::*` 链
    // （diff_overlay → vcs_panel → workspace）按名可见，无需写全路径。
    remote_files::remote_call(|| async move {
        crate::ssh_session::exec_capture(&destination, &command, b"", DIFF_BUDGET).await.map_err(
            |err| {
                // 折叠进统一 Err 合同前保留原因（run_git 失败日志同款）。
                log::debug!("git diff exec failed in {destination}: {err}");
            },
        )
    })
    .await
}

#[cfg(test)]
async fn remote_exec(_destination: &str, _command: &str) -> Option<Result<String, ()>> {
    None
}

/// unified diff 参数（本地/远端共用；远端在 git -C 后追加）。
fn diff_args(semantics: Semantics, path: &str) -> Vec<String> {
    let mut args = vec![
        "diff".to_string(),
        "--no-color".to_string(),
        "--no-ext-diff".to_string(),
        "--no-textconv".to_string(),
    ];
    match semantics {
        Semantics::Staged => args.push("--cached".to_string()),
        Semantics::ConflictVsHead => args.push("HEAD".to_string()),
        _ => {},
    }
    args.push("--".to_string());
    args.push(path.to_string());
    args
}

/// 本地阻塞取数（跑在 background_spawn 上）。镜像 read_git 的命令构造：
/// safe.directory 一次调用限定 + --no-optional-locks；错误经 run_git 记日志，
/// 调用方拿到统一 Err。WSL 来宾站点转交 [`wsl_blocking`]——同是宿主上的阻塞
/// 子进程，只是进发行版执行。
pub(super) fn local_blocking(site: &Site, path: &str, semantics: Semantics) -> Result<Fetched, ()> {
    if let Site::Wsl { .. } = site {
        return wsl_blocking(site, path, semantics);
    }
    let Site::Local { root } = site else { return Err(()) };
    if semantics == Semantics::Untracked {
        return read_untracked(&root.join(path));
    }
    let args = diff_args(semantics, path);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let safe_directory = format!("safe.directory={}", root.display());
    let location = root.display().to_string();
    let mut cmd = std::process::Command::new("git");
    cmd.args(["-c", &safe_directory, "--no-optional-locks"]).args(&arg_refs).current_dir(root);
    let text = crate::display::side_panel::run_git(cmd, &arg_refs, &location, Some(DIFF_BUDGET))
        .ok_or(())?;
    Ok(parse_diff_text(&text))
}

/// WSL 来宾命令拼装（`wsl.exe -d <distro> --exec` 之后的参数）：与快照
/// `read_git_wsl`、合并编辑器 `git_command` 同一形态——`git -C <来宾 cwd>`，
/// 参数逐个独立送达、不经 shell，路径与 porcelain v2 的 cwd 相对路径同一
/// 基准。未跟踪文件与远端同款 `head -c` 直读，根与路径拼成绝对来宾路径。
pub(super) fn wsl_args(site: &Site, path: &str, semantics: Semantics) -> Vec<String> {
    let Site::Wsl { root, .. } = site else { unreachable!("wsl_args on a non-guest site") };
    if semantics == Semantics::Untracked {
        return vec![
            "head".into(),
            "-c".into(),
            UNTRACKED_BYTES.to_string(),
            "--".into(),
            format!("{root}/{path}"),
        ];
    }
    let mut args =
        vec!["git".to_owned(), "-C".to_owned(), root.clone(), "--no-optional-locks".to_owned()];
    args.extend(diff_args(semantics, path));
    args
}

/// WSL 来宾阻塞取数（跑在 background_spawn 上）：命令见 [`wsl_args`]，进程
/// 往返经 [`wsl_capture`]。`head -c` 已按 [`UNTRACKED_BYTES`] 截断，输出顶到
/// 上限即按「可能还有更多」保守标记（远端同款）。
///
/// 为什么必须有这个站点：WSL 来宾快照由 `read_git_wsl` 在来宾里抓取，取数
/// 也得进同一个来宾——宿主 git 够不到 `/home/…`（UNC 依赖 9P，见
/// `shell_detect::wsl_unc_cwd`），拿来宾 POSIX 串当宿主 `current_dir` 会在
/// spawn 就失败。
pub(super) fn wsl_blocking(site: &Site, path: &str, semantics: Semantics) -> Result<Fetched, ()> {
    let Site::Wsl { distro, root } = site else { return Err(()) };
    let args = wsl_args(site, path, semantics);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let stdout = wsl_capture(distro, &arg_refs, &format!("{distro}:{root}")).ok_or(())?;
    if semantics == Semantics::Untracked {
        return Ok(untracked_from_capped(&stdout));
    }
    Ok(parse_diff_text(&stdout))
}

/// 来宾命令的 stdout 捕获：`wsl_exec_command` + `run_git`（隐藏控制台窗口、
/// DIFF_BUDGET 预算、失败日志）。测试环境不发起 `wsl.exe`——发行版有无、是否
/// 已启动都随机器而异——返回 `None`，调用方按「来宾不可用」收 Err，与
/// [`remote_exec`] 的测试合同一致。
#[cfg(not(test))]
fn wsl_capture(distro: &str, args: &[&str], location: &str) -> Option<String> {
    let mut cmd = crate::shell_detect::wsl_exec_command(distro, None);
    cmd.args(args);
    crate::display::side_panel::run_git(cmd, args, location, Some(DIFF_BUDGET))
}

#[cfg(test)]
fn wsl_capture(_distro: &str, _args: &[&str], _location: &str) -> Option<String> {
    None
}

/// unified 文本 → Fetched：先识别 git 的二进制行，再走 Patch 解析；解析
/// 失败（含 combined diff、超限）降级 Raw（截 2000 行）。空输出（无改动）
/// 走空 Patch，落地端归入「无文本改动」而不是空白原文。
pub(super) fn parse_diff_text(text: &str) -> Fetched {
    if text.lines().any(|line| line.starts_with("Binary files ") && line.ends_with("differ")) {
        return Fetched::Binary;
    }
    if text.trim().is_empty() {
        return Fetched::Patch(empty_patch());
    }
    match crate::native_result_model::diff::Patch::parse(text, false) {
        Ok(patch) => Fetched::Patch(patch),
        Err(_) => {
            // 先 take 再 collect：多 MB 的原文不做全量物化，只留上限 + 1 行
            // 供 truncated 判定。
            let mut lines: Vec<String> =
                text.lines().take(DISPLAY_LINES + 1).map(str::to_string).collect();
            let truncated = lines.len() > DISPLAY_LINES;
            lines.truncate(DISPLAY_LINES);
            Fetched::Raw { lines, truncated }
        },
    }
}

fn empty_patch() -> crate::native_result_model::diff::Patch {
    crate::native_result_model::diff::Patch {
        preamble: std::sync::Arc::from(""),
        files: Vec::new(),
    }
}

/// 未跟踪文件全文读取。读失败（文件已消失等）走 Err → Error 态可重试，
/// 不误报「二进制」；先按原字节做 8KB NUL 探针（避免全文扫描），再交给
/// 本地/远端共用的 [`untracked_from_lossy`]。
fn read_untracked(path: &Path) -> Result<Fetched, ()> {
    let bytes = std::fs::read(path).map_err(|_| ())?;
    let full_len = bytes.len();
    let probe = &bytes[..full_len.min(8 * 1024)];
    if probe.contains(&0) {
        return Ok(Fetched::Binary);
    }
    let bytes = &bytes[..full_len.min(UNTRACKED_BYTES)];
    let text = String::from_utf8_lossy(bytes);
    Ok(untracked_from_lossy(&text, full_len))
}

/// 未跟踪全文 → 展示模型（本地字节与远端文本共用）：NUL 判二进制
/// （from_utf8_lossy 保留 NUL 为 U+0000），行数上限截断。`full_len` 是
/// 截断前的完整长度：本地传原始字节长；远端 head -c 已按字节上限截断，
/// 真实长度不可知，输出顶到上限时按「可能还有更多」保守标记。
fn untracked_from_lossy(text: &str, full_len: usize) -> Fetched {
    if text.contains('\0') {
        return Fetched::Binary;
    }
    let mut lines: Vec<String> = text.lines().take(DISPLAY_LINES + 1).map(str::to_string).collect();
    let truncated = lines.len() > DISPLAY_LINES || full_len > UNTRACKED_BYTES;
    lines.truncate(DISPLAY_LINES);
    Fetched::Untracked { lines, truncated }
}

/// `head -c` 已按字节上限截断的全文（远端/WSL 同款）：真实长度不可知，输出
/// 顶到上限时按「可能还有更多」保守标记（恰好等于上限的文件会多一个截断
/// 提示，无害）。
fn untracked_from_capped(text: &str) -> Fetched {
    let full_len = if text.len() >= UNTRACKED_BYTES { UNTRACKED_BYTES + 1 } else { text.len() };
    untracked_from_lossy(text, full_len)
}

/// 发起一次 diff 获取（本地后台线程 / 远端 SSH 通道）。generation 作废
/// 合同在 apply 端。
pub(super) fn spawn(
    generation: u64,
    target: &super::OverlayTarget,
    cx: &mut Context<'_, NebulaWorkspace>,
) {
    let site = target.site.clone();
    let path = target.path.clone();
    let semantics = target.semantics;
    match site {
        Site::Local { .. } | Site::Wsl { .. } => {
            cx.spawn(async move |this, cx| {
                let fetched = cx
                    .background_spawn(async move { local_blocking(&site, &path, semantics) })
                    .await;
                let _ = this.update(cx, |workspace, cx| {
                    workspace.apply_fetch_result(generation, fetched, cx);
                });
            })
            .detach();
        },
        Site::Remote { .. } => {
            let command = remote_command(&site, &path, semantics);
            let Site::Remote { destination, .. } = site else { unreachable!() };
            cx.spawn(async move |this, cx| {
                let result = remote_exec(&destination, &command).await;
                let fetched = match result {
                    // 网络 runtime 起不来：与远端 Git 面板同款「连接不可用」。
                    None => Err(()),
                    Some(Ok(stdout)) => Ok(if semantics == Semantics::Untracked {
                        untracked_from_capped(&stdout)
                    } else {
                        parse_diff_text(&stdout)
                    }),
                    Some(Err(())) => Err(()),
                };
                let _ = this.update(cx, |workspace, cx| {
                    workspace.apply_fetch_result(generation, fetched, cx);
                });
            })
            .detach();
        },
    }
}
