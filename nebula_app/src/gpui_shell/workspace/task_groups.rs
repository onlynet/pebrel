//! 侧栏统一列表的行模型：项目组头与条目、「最近任务」分区的分区头与条目
//! 全部展开成**一个** [`SidebarRow`] 序列，由单一窗口化滚动容器消费（见
//! [`NebulaWorkspace::sidebar_list_rows`]）；「当前任务」分区头不进列表，
//! 钉在滚动区上方。
//!
//! 组顺序（用户 2026-12-08 裁定）：段内先按首见序排好，再叠加用户的置顶与
//! 拖动——置顶组浮在本段最上（后点置顶的排上面），其余按手动顺序、没拖过
//! 的保持首见序排在其后。状态只在内存（同折叠表），实现见 [`GroupOrder`]
//! 与 [`group_drag`]。
//!
//! TABS 分组由 pane 的 cwd 派生：同一 git 仓库（或同一 cwd）的 tab 归一组，
//! 组头带项目名、分支 chip 与折叠箭头。组不是用户数据，**不参与 tab 顺序**；
//! 「当前任务」内部分两段：本地组在上、SSH 主机在下（用户 10-19 裁定；段间
//! 独立分隔行已按 2026-11-06 裁定撤掉，分隔交给「SSH 主机」子分区头自带的
//! hairline），段内按**首见序**（组首次出现 ≈ 每个项目
//! 第一个 tab 的创建顺序）排列，点击切换任务不改任何排序输入。git 仓库根的
//! 探测只发生在事件路径（见
//! [`NebulaWorkspace::resolve_project_group`]），render 路径永远只查内存，
//! 不做任何磁盘 IO。
//!
//! 行高不再均匀（分区头 32–34px、组头 26px、条目两行），所以窗口化滚动
//! 用前缀和（见 [`row_top_offsets`]）；滚轮仍按整行步进。条目行留固定两行
//! 副行槽（摘要/标题自动换行最多两行），行高由 [`RowMetrics`] 纯函数推导
//! ——按内容变高会让未渲染行的前缀和失真。目录树引导线（含肘形连接）由
//! [`tree_guides`] 从同一行模型推导，垫在行底之下绘制。

use std::collections::HashMap;
use std::path::Path;

use gpui::{App, SharedString};

use nebula_settings::DensityName;

use super::*;

/// 兜底组键：cwd 尚未上报（新 pane）或非终端 tab（设置/文档/图片）。
/// 绝不会与真实组键撞车——本地 cwd 恒为绝对路径、SSH 键是目的地串。
pub(super) const WORKSPACE_GROUP_KEY: &str = "workspace";

/// 侧栏分组的呈现状态（住在 workspace 上，不持久化，render 只查内存）：
/// - `collapsed`：组头折叠表，`toggle_sidebar_group` 翻转；
/// - `chip_hover`：共享时钟组头 tooltip 的指针位置（组键，2026-11-09
///   裁定）——`Some`＝指针正停在该组截断的分支 chip 上，由 chip 的
///   on_hover 维护；组头行级 tooltip 观察实体按它即时切换内容；
/// - `pin_hover`：同 `chip_hover`，指针停在该组组头的置顶钮上——行级
///   tooltip 据此切「置顶 / 取消置顶」（显示时序与分支名提示同一套共享
///   时钟，用户 2026-12-08 裁定）；
/// - `order`：组的置顶与手动顺序（用户 2026-12-08 裁定）；
/// - `group_drag`：进行中的整组拖动（见 [`group_drag`]）。
#[derive(Default)]
pub(super) struct SidebarGroupState {
    pub(super) collapsed: HashMap<SharedString, bool>,
    pub(super) chip_hover: Option<SharedString>,
    pub(super) pin_hover: Option<SharedString>,
    pub(super) order: GroupOrder,
    pub(super) group_drag: Option<group_drag::GroupDrag>,
}

impl SidebarGroupState {
    /// 整组拖动已激活（全窗罩层据此接管指针）。
    pub(super) fn group_drag_active(&self) -> bool {
        self.group_drag.as_ref().is_some_and(|drag| drag.active)
    }
}

/// 本地段的组顺序容器键；SSH 子组的容器是主机头键（`ssh:{dest}`）。
/// 组键恒为绝对路径或 `ssh:` 前缀串，不会与它撞车。
pub(super) const LOCAL_GROUP_SCOPE: &str = "local";

/// 侧栏组的置顶与手动顺序（用户 2026-12-08 裁定；住在内存、不持久化）。
///
/// 每个容器（本地段 / 每台 SSH 主机）各记两条序列，成员是组键：
/// - `pinned`：置顶组，下标 0 在最上——点置顶插到队首，所以**后点置顶的
///   排上面**；在置顶区内拖动即重排这条序列；
/// - `manual`：未置顶组的手动顺序——拖动落地时写入；置顶不删它在这里的
///   位置，**取消置顶就回到原来的位置**。
///
/// 两条序列都保留暂时没有任务的组键（组重新出现还在原位、还置顶）。没进过
/// `manual` 的组按首见序排在序列成员之后。
#[derive(Default)]
pub(super) struct GroupOrder {
    pinned: HashMap<SharedString, Vec<SharedString>>,
    manual: HashMap<SharedString, Vec<SharedString>>,
}

impl GroupOrder {
    pub(super) fn is_pinned(&self, scope: &SharedString, key: &SharedString) -> bool {
        self.pinned.get(scope).is_some_and(|keys| keys.contains(key))
    }

    /// 点置顶钮：未置顶 → 插到置顶序列队首，返回 `true`；已置顶 → 摘掉，
    /// 返回 `false`（回到 `manual` 里的原位置，没拖过则按首见序）。
    pub(super) fn toggle_pin(&mut self, scope: &SharedString, key: &SharedString) -> bool {
        let pinned = self.pinned.entry(scope.clone()).or_default();
        match pinned.iter().position(|pinned| pinned == key) {
            Some(at) => {
                pinned.remove(at);
                false
            },
            None => {
                pinned.insert(0, key.clone());
                true
            },
        }
    }

    /// 把某容器按首见序（含兜底垫底规则）排好的 `base` 叠加成显示顺序：
    /// 置顶组按置顶序列在前，其余按手动序列、缺省的保持 `base` 相对顺序。
    pub(super) fn sort(&self, scope: &SharedString, base: &[SharedString]) -> Vec<SharedString> {
        let manual = self.manual.get(scope);
        let mut rest: Vec<&SharedString> =
            base.iter().filter(|key| !self.is_pinned(scope, key)).collect();
        rest.sort_by_key(|key| {
            manual
                .and_then(|keys| keys.iter().position(|member| member == *key))
                .unwrap_or(usize::MAX)
        });
        let mut ordered: Vec<SharedString> = self
            .pinned
            .get(scope)
            .map(|keys| keys.iter().filter(|key| base.contains(key)).cloned().collect())
            .unwrap_or_default();
        ordered.extend(rest.into_iter().cloned());
        ordered
    }

    /// 整组拖动落地（落点换算见 [`group_drag`]）：`displayed` 是同容器其他
    /// 组按显示顺序的键（置顶组在前），`insert_at` 是落点在其中的下标（＝
    /// 插到第几个组之前，等于长度即排到最后），`into_pinned` 是落点所在区。
    pub(super) fn drop_group(
        &mut self,
        scope: &SharedString,
        key: &SharedString,
        displayed: &[SharedString],
        insert_at: usize,
        into_pinned: bool,
    ) {
        let (pinned_others, unpinned_others): (Vec<&SharedString>, Vec<&SharedString>) =
            displayed.iter().partition(|other| self.is_pinned(scope, other));
        if into_pinned {
            // 置顶区内的下标＝显示下标（落点之前的都是置顶组）。留在 manual
            // 里的原位置不动，日后取消置顶还回得去。
            let mut order = pinned_others;
            order.insert(insert_at.min(order.len()), key);
            write_sibling_order(self.pinned.entry(scope.clone()).or_default(), &order);
            return;
        }
        if let Some(pinned) = self.pinned.get_mut(scope) {
            pinned.retain(|pinned| pinned != key);
        }
        let at = insert_at.saturating_sub(pinned_others.len());
        let mut order = unpinned_others;
        order.insert(at.min(order.len()), key);
        write_sibling_order(self.manual.entry(scope.clone()).or_default(), &order);
    }
}

/// 把现存同层组的新顺序整块写进序列：序列里已有其中成员的话落在第一个
/// 成员原来的位置，否则追加到末尾；不在 `siblings` 里的成员（暂时没有任务
/// 的组）保持相对位置不动。
fn write_sibling_order(seq: &mut Vec<SharedString>, siblings: &[&SharedString]) {
    let at = seq
        .iter()
        .position(|member| siblings.iter().any(|sibling| *sibling == member))
        .unwrap_or(seq.len());
    seq.retain(|member| !siblings.iter().any(|sibling| *sibling == member));
    let at = at.min(seq.len());
    seq.splice(at..at, siblings.iter().map(|sibling| (*sibling).clone()));
}

/// 组头行高（逻辑 px）。比条目矮一档：它是分类标签，不是命中目标优先级
/// 最高的条目，但 26px 仍高于 20px 的最小命中区起点。
pub(super) const GROUP_HEADER_H: f32 = 26.0;

/// 分组侧栏分区头（当前任务/SSH 主机/最近任务）行高（逻辑 px）：与组头
/// 同高的紧凑档（2026-11-06 裁定），层级靠字号与 hairline 区分。经典侧栏
/// 的分区行高仍是 `tab_scroll::tab_row_height`（main 原样，勿改）。
pub(super) const SECTION_HEADER_H: f32 = 26.0;

/// 组头折叠箭头槽宽（最左列）与分支图标边长（与 tag 字号同档）。
pub(super) const GROUP_CHEVRON_SLOT_W: f32 = 16.0;
const GROUP_BRANCH_ICON_SIZE: f32 = 12.0;
/// 组头置顶钮（计数右侧）：图标边长与分支图标同档，命中区大一圈。
const GROUP_PIN_ICON: f32 = 12.0;
const GROUP_PIN_SLOT: f32 = 18.0;

pub(super) mod group_drag;

/// 分组条目（第一行标题 + 最多两行副行摘要）的行高派生输入：密度决定
/// 第一行带，界面字号决定副行行高（大字号下不被固定带裁掉）。
/// 侧栏文字档位与动作钮尺寸。上游 v2.6.6 的经典列表改用 `label_px` /
/// `11px × ui_scale` 并删掉了这组常量；分组树、组头与最近任务沿用 v2.4.0
/// 时代的原档位，故在分支自有文件里保留原值。
pub(super) const SIDEBAR_TITLE_SCALE: f32 = 0.82;
pub(super) const SIDEBAR_TAG_SCALE: f32 = 0.80;
pub(super) const SIDEBAR_MENU_W: f32 = 20.0;
pub(super) const SIDEBAR_PLUS_SIZE: f32 = 20.0;

#[derive(Clone, Copy, Debug)]
pub(super) struct RowMetrics {
    density: DensityName,
    label_px: f32,
}

impl RowMetrics {
    pub(super) fn new(density: DensityName, label_px: f32) -> Self {
        Self { density, label_px }
    }
}

/// 副行字号（tag 档）与行高。
pub(super) fn subline_font_px(metrics: &RowMetrics) -> f32 {
    metrics.label_px * SIDEBAR_TAG_SCALE
}

pub(super) fn subline_line_height(metrics: &RowMetrics) -> f32 {
    (subline_font_px(metrics) * 1.30).ceil()
}

/// 条目行高 = 第一行带（Standard 30 / Compact 26）+ **固定两行**副行槽 +
/// 2px 底距。副行槽固定两行：窗口化滚动要求行高由 (row, metrics) 纯函数
/// 推导，按内容变高会让未渲染行的前缀和失真；一行摘要也保留两行带，
/// 留白换稳定。
/// 条目第一行带高度（Standard 30 / Compact 26）。
pub(super) fn headline_band(metrics: &RowMetrics) -> f32 {
    match metrics.density {
        DensityName::Standard => 30.0,
        DensityName::Compact => 26.0,
    }
}

pub(super) fn sidebar_entry_height(metrics: &RowMetrics) -> f32 {
    headline_band(metrics) + 2.0 * subline_line_height(metrics) + 2.0
}

/// 目录树引导线的 x 坐标（相对内容列左缘）：一级竖线对齐组头折叠箭头
/// 中心；条目图标列（[`tree_icon_left`]）在摘要交点的右侧再让出一档，
/// 给摘要肘形横臂留出可见长度。
pub(super) const TREE_X_L1: f32 = 16.0;
pub(super) const TREE_X_L2: f32 = 32.0;
/// 条目行图标列左缘（一级竖线 → 摘要交点 → 图标列三档缩进）。
pub(super) const TREE_ICON_LEFT: f32 = 44.0;
/// 树线粗细：1px 在高 DPI 下几乎不可读，统一 2px 才能读出「T」字形。
pub(super) const GUIDE_THICKNESS: f32 = 2.0;

/// 条目行图标列左缘（一级竖线 → 摘要交点 → 图标列三档缩进）。SSH 主机的
/// 子组不缩进（用户 10-13 裁定），与本地组共用同一档位。
pub(super) fn tree_icon_left() -> f32 {
    TREE_ICON_LEFT
}

/// 条目第一行任务名与第二行摘要/标题的文字左缘（图标列 + gap，两者对齐）。
pub(super) fn tree_text_left() -> f32 {
    tree_icon_left() + TAB_LABEL_ICON_W + 8.0
}

/// 一段树线（内容列坐标系里的矩形）。selector 为
/// `sidebar-guide-{kind}-{group}-{tag}`：kind 取 `l1`（一级竖线，tag=0）、
/// `elbow`（任务名肘形横臂）、`sumv`（摘要悬挂竖线）、`sume`（摘要肘形
/// 横臂），tag=组内子行序号，保证唯一。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TreeGuide {
    pub(super) group: usize,
    pub(super) kind: &'static str,
    pub(super) tag: usize,
    /// (x, y, w, h)。
    pub(super) bounds: (f32, f32, f32, f32),
}

/// 统一行模型的目录树线段（两级肘形：任务名是项目的子节点，摘要又挂
/// 在任务名之下）：
///
/// ```text
/// ▾ SSH host.example.com  ← 主机头是纯容器行：不画主机级树线、子组不
///                            缩进（用户 10-13 裁定，与本地组同几何）
/// ▾ [project]             ← 项目子组：与本地组同档位的任务肘形
/// ┊ ── 任务名              ← 任务肘形（T 字：非末子的一级竖线继续向下）
/// ┊   ── 摘要第一行        ← 摘要悬挂竖线 + 肘形横臂指向摘要首行
/// ┊       第二行续          （摘要块是任务名的唯一子树，肘形收口）
/// ┊ ── 下一个任务名
/// ```
///
/// SSH 子组与本地组共用同一套脊柱 x（[`TREE_X_L1`]/[`TREE_X_L2`]/
/// [`tree_icon_left`]）。折叠容器没有子行（行模型不含），天然不产出线段。
/// y 相对可见窗口首行，越出视口的线段按视口裁剪、空段丢弃。
pub(super) fn tree_guides(
    rows: &[SidebarRow],
    offsets: &[f32],
    first_visible_top: f32,
    viewport_h: f32,
    metrics: &RowMetrics,
) -> Vec<TreeGuide> {
    fn push_vertical(
        guides: &mut Vec<TreeGuide>,
        group: usize,
        kind: &'static str,
        tag: usize,
        x: f32,
        top: f32,
        bottom: f32,
        viewport_h: f32,
    ) {
        let top = top.max(0.0);
        let bottom = bottom.min(viewport_h);
        if bottom - top >= 1.0 {
            guides.push(TreeGuide {
                group,
                kind,
                tag,
                bounds: (x, top, GUIDE_THICKNESS, bottom - top),
            });
        }
    }

    fn push_horizontal(
        guides: &mut Vec<TreeGuide>,
        group: usize,
        kind: &'static str,
        tag: usize,
        x: f32,
        right: f32,
        y: f32,
        viewport_h: f32,
    ) {
        if y >= 0.0 && y <= viewport_h && right - x >= 1.0 {
            guides.push(TreeGuide {
                group,
                kind,
                tag,
                bounds: (x, y - GUIDE_THICKNESS * 0.5, right - x, GUIDE_THICKNESS),
            });
        }
    }

    let elbow_dy = headline_band(metrics) * 0.5;
    let line_h = subline_line_height(metrics);
    let entry_h = sidebar_entry_height(metrics);
    // 摘要第一行的中心：副行带自底向上排（底 2px 边距 + 两行行高）。
    let summary_elbow_dy = entry_h - 2.0 - 2.0 * line_h + line_h * 0.5;
    let mut guides = Vec::new();
    let mut group = 0usize;
    let mut i = 0usize;
    while i < rows.len() {
        // SSH 主机头是纯容器行，不画主机级树线：主机横臂的终点会正落在
        // 子组折叠箭头槽上，压住子组的折叠箭头（用户 10-13 裁定移除）。
        // 只让过行本身：子级（项目组头）由外层循环继续各自处理，产出它们
        // 自己的任务肘形。
        if matches!(rows[i], SidebarRow::HostHeader { .. }) {
            i += 1;
            continue;
        }
        let group_header = match &rows[i] {
            SidebarRow::GroupHeader { collapsed, .. } => Some(*collapsed),
            SidebarRow::RecentGroupHeader { collapsed, .. } => Some(*collapsed),
            _ => None,
        };
        let Some(collapsed) = group_header else {
            i += 1;
            continue;
        };
        let mut j = i + 1;
        while j < rows.len()
            && matches!(rows[j], SidebarRow::Tab { .. } | SidebarRow::RecentSession(_))
        {
            j += 1;
        }
        if !collapsed && j > i + 1 {
            let spine = TREE_X_L1;
            let summary_spine = TREE_X_L2;
            // 摘要肘形横臂终点：摘要文字左缘左侧留 4px 呼吸。
            let summary_arm_right = tree_text_left() - 4.0;
            let header_center = offsets[i] + GROUP_HEADER_H * 0.5 - first_visible_top;
            let last_elbow = offsets[j - 1] + elbow_dy - first_visible_top;
            // 一级竖线：组头中心 → 末子任务肘形（末子的 └ 收口）。
            push_vertical(
                &mut guides,
                group,
                "l1",
                0,
                spine,
                header_center,
                last_elbow,
                viewport_h,
            );
            for (tag, child) in ((i + 1)..j).enumerate() {
                let top = offsets[child] - first_visible_top;
                let elbow_y = top + elbow_dy;
                // 任务名肘形：横臂从一级竖线指向图标列，左缘留 4px 呼吸
                //（用户 10-19 裁定：与摘要肘形的间距一致，不再贴住图标）。
                push_horizontal(
                    &mut guides,
                    group,
                    "elbow",
                    tag,
                    spine,
                    tree_icon_left() - 4.0,
                    elbow_y,
                    viewport_h,
                );
                // 摘要悬挂竖线：任务肘形交点下方 → 摘要肘形（└ 收口，
                // 摘要是任务名的唯一子树）。
                let summary_y = top + summary_elbow_dy;
                push_vertical(
                    &mut guides,
                    group,
                    "sumv",
                    tag,
                    summary_spine,
                    elbow_y,
                    summary_y,
                    viewport_h,
                );
                // 摘要肘形横臂：指向摘要第一行文字。
                push_horizontal(
                    &mut guides,
                    group,
                    "sume",
                    tag,
                    summary_spine,
                    summary_arm_right,
                    summary_y,
                    viewport_h,
                );
            }
        }
        group += 1;
        i = j.max(i + 1);
    }
    guides
}

/// 一个 tab 的分组归属，由 [`NebulaWorkspace::tab_group_info`] 推导。
#[derive(Clone, Debug)]
pub(super) struct TabGroupInfo {
    /// `Some(destination)`：SSH pane（`TerminalLaunch::Ssh`），在侧栏呈
    /// 「主机头 → 项目子组」两级；本地 pane 为 `None`，直接一级组。
    pub(super) host: Option<SharedString>,
    /// 组键：git 仓库根 / cwd / [`WORKSPACE_GROUP_KEY`]；SSH 为
    /// `ssh:{dest}|{git_root|cwd|workspace}`（见 [`super::task_groups_ssh`]）。
    pub(super) key: SharedString,
    /// 组头显示名（组键的末级目录名；SSH 兜底子组为
    /// [`WORKSPACE_GROUP_KEY`] 哨兵，渲染层翻译成「工作区」）。
    pub(super) name: SharedString,
    /// 分支 chip 文本；空分支不画。
    pub(super) branch: Option<SharedString>,
}

/// cwd 是否够格成组：Windows 绝对路径（有盘符）或 Unix 风格绝对路径。
/// 后者是 WSL/MSYS 家族 shell（fish、bash）经 OSC 7 上报的形态——
/// Windows 的 `Path::is_absolute` 对 `/mnt/d/…` 判 false，直接拒掉会让
/// 「进入 fish 后 cd」的 tab 永远落在「工作区」兜底组（用户 10-10 报障）。
/// 远端（SSH）cwd 是 Unix 绝对路径，同一判据直接复用。
pub(super) fn groupable_cwd(cwd: &str) -> bool {
    let trimmed = cwd.trim();
    if trimmed.is_empty() {
        return false;
    }
    // 组键是字符串语义，不是本机文件系统语义：Windows 盘符形态
    // （`D:\…`，来自远端/历史 cwd）在任何宿主上都必须可组，
    // `Path::is_absolute` 在非 Windows 宿主上对它判 false。
    let bytes = trimmed.as_bytes();
    let drive = bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && matches!(bytes.get(2), Some(b'/') | Some(b'\\'));
    Path::new(trimmed).is_absolute() || trimmed.starts_with('/') || drive
}

/// 挂载形态的 cwd → 宿主盘路径串，非挂载形态原样返回。折叠本身在
/// [`crate::platform::host_paths::mounted_host_path`] 单点实现——左侧分组、本地文件树
/// 与 Git 视图（经 `TerminalView::local_cwd`）共用同一变换，两侧不会各折
/// 各的。折回宿主路径后：git 根探测、与本地 tab 的组键合并都自然成立；
/// `/home/…` 等来宾自有路径保持 Unix 串，组名仍取末级目录。
fn host_group_path(cwd: &str) -> String {
    let trimmed = cwd.trim();
    crate::platform::host_paths::mounted_host_path(trimmed)
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| trimmed.to_owned())
}

/// 本地 pane 的项目身份：cwd →（组键根 + 当前分支）。两者都从 cwd 派生
/// （根走 stat 链、分支读 `.git/HEAD`），**不看标题协议**——fish 等无集成
/// 嵌套 shell 里标题静默，分组与分支 chip 仍跟着 cwd 走（用户 10-15 裁定：
/// 先拿 cwd，再由 cwd 取 git 状态；有则项目分组+分支，无则目录分组）。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LocalProject {
    pub(super) root: SharedString,
    /// 仓库根的当前分支；非仓库为 `None`。
    pub(super) branch: Option<SharedString>,
}

/// 侧栏列表的一行：分区头、主机头、项目组头或条目（tab / 最近会话）。
#[derive(Clone, Debug, PartialEq)]
pub(super) enum SidebarRow {
    /// 「SSH 主机」子分区头（本地段之后）：折叠时收起所有主机块，只留本行。
    SshSectionHeader {
        /// SSH 段 tab 总数（所有主机之和）。
        count: usize,
        collapsed: bool,
    },
    /// SSH 主机头（顶级容器，键 `ssh:{dest}`）：内含项目子组
    /// （[`SidebarRow::GroupHeader`]），不直接含条目。子组不缩进（用户
    /// 10-13 裁定），与本地组同一几何档位。
    HostHeader {
        key: SharedString,
        /// 主机显示名（SSH 目的地全串，或 profile 标签）。
        name: SharedString,
        tabs: usize,
        collapsed: bool,
    },
    GroupHeader {
        key: SharedString,
        name: SharedString,
        branch: Option<SharedString>,
        /// 组内 tab 数（组头右侧的小计数）。
        tabs: usize,
        collapsed: bool,
        /// 已置顶（浮在本段最上，组头置顶钮高亮）。
        pinned: bool,
    },
    Tab {
        ix: usize,
    },
    /// 「最近任务」分区头。
    RecentSectionHeader {
        count: usize,
        collapsed: bool,
    },
    /// 最近任务的项目组头；`collapse_key` 已带 `recent:` 前缀（见
    /// [`recent_sessions::RECENT_GROUP_KEY_PREFIX`]）。
    RecentGroupHeader {
        collapse_key: SharedString,
        name: SharedString,
        sessions: usize,
        collapsed: bool,
    },
    RecentSession(RecentSessionRow),
    /// 扫描中/暂无历史的占位行。
    RecentStatus {
        scanning: bool,
    },
}

/// 一条最近会话的最小展示快照（行模型逐帧重建，克隆量与旧
/// `recent_groups` 一致；完整语义与点击恢复见 `recent_sessions`）。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct RecentSessionRow {
    pub(super) source: crate::ai_agents::AgentKind,
    pub(super) id: SharedString,
    pub(super) title: SharedString,
    pub(super) project: SharedString,
    pub(super) modified: std::time::SystemTime,
    /// 无 resume 命令的来源渲染为禁用态。
    pub(super) resumable: bool,
}

/// 把每个 tab 的分组归属聚合成分组行列表（本地一级组 + SSH「主机 → 项目」
/// 两级容器）。
///
/// 顺序（用户 10-19 裁定）：「当前任务」内部分两段——**本地组在上、SSH
/// 主机在下**；有 SSH 内容时出「SSH 主机」子分区头（可独立折叠，折叠时收起
/// 全部主机块），本地段与 SSH 段都有内容时中间再加一条分隔行。段内按**首见
/// 序**（组/主机在 `infos` 中首次出现，≈ 每个项目第一个 tab 的创建顺序）
/// 排列：本地兜底组垫本地段底、主机内兜底子组（cwd 未知）垫主机底。组内
/// 保持 `tabs` Vec 顺序——分组是呈现，不改变存储顺序，右键/键盘等按下标
/// 寻址的路径全部不受影响。
///
/// 以上是首见序基线；[`grouped_rows_with_order`] 再在同一容器（本地段 /
/// 每台 SSH 主机）内叠加用户的置顶与手动顺序（用户 2026-12-08 裁定），容器
/// 之间不互通——本地组浮不到 SSH 段之前，SSH 子组出不了自己的主机。
/// 不带用户顺序的入口只给基线断言的测试用。
#[cfg(test)]
pub(super) fn grouped_rows(
    infos: &[TabGroupInfo],
    collapsed: &HashMap<SharedString, bool>,
    ssh_section_collapsed: bool,
) -> Vec<SidebarRow> {
    grouped_rows_with_order(infos, collapsed, ssh_section_collapsed, &GroupOrder::default())
}

pub(super) fn grouped_rows_with_order(
    infos: &[TabGroupInfo],
    collapsed: &HashMap<SharedString, bool>,
    ssh_section_collapsed: bool,
    order: &GroupOrder,
) -> Vec<SidebarRow> {
    struct Group {
        info: TabGroupInfo,
        tabs: Vec<usize>,
        seen: usize,
    }
    /// 顶层容器：本地组各自成项；SSH 子组挂进主机桶。
    enum Top {
        Local(Group),
        Host { host: SharedString, destination: SharedString, groups: Vec<Group>, seen: usize },
    }
    /// 按 `order` 给出的键序重排同一批组引用（容器内叠加用户的置顶 / 手动
    /// 顺序）；只动引用，行内容不变。
    fn ordered<'a>(
        groups: &[&'a Group],
        scope: &SharedString,
        order: &GroupOrder,
    ) -> Vec<&'a Group> {
        let keys: Vec<SharedString> = groups.iter().map(|group| group.info.key.clone()).collect();
        order
            .sort(scope, &keys)
            .into_iter()
            .map(|key| {
                groups
                    .iter()
                    .copied()
                    .find(|group| group.info.key == key)
                    .expect("sort permutes the same keys")
            })
            .collect()
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for (ix, info) in infos.iter().enumerate() {
        match index.get(info.key.as_ref()) {
            Some(&at) => {
                let group = &mut groups[at];
                group.tabs.push(ix);
                if group.info.branch.is_none() {
                    group.info.branch = info.branch.clone();
                }
            },
            None => {
                index.insert(info.key.as_ref(), groups.len());
                groups.push(Group { info: info.clone(), tabs: vec![ix], seen: groups.len() });
            },
        }
    }
    let mut tops: Vec<Top> = Vec::new();
    let mut top_index: HashMap<SharedString, usize> = HashMap::new();
    for group in groups {
        let top_key = group.info.host.as_ref().map_or_else(
            || group.info.key.clone(),
            |destination| super::task_groups_ssh::host_key(destination),
        );
        match top_index.get(&top_key) {
            Some(&at) => match &mut tops[at] {
                Top::Host { groups: children, .. } => children.push(group),
                // 同一 top 键不可能既是本地组又是主机：主机键带 `ssh:` 前缀。
                Top::Local(_) => unreachable!("host keys never collide with local group keys"),
            },
            None => {
                top_index.insert(top_key.clone(), tops.len());
                match group.info.host.clone() {
                    Some(destination) => tops.push(Top::Host {
                        host: top_key,
                        destination,
                        groups: vec![group],
                        seen: tops.len(),
                    }),
                    None => tops.push(Top::Local(group)),
                }
            },
        }
    }
    // 主机内子组排序：兜底子组垫底，其余按首见序。
    for top in &mut tops {
        if let Top::Host { destination, groups, .. } = top {
            let fallback = super::task_groups_ssh::fallback_child_key(destination);
            groups.sort_by(|a, b| {
                let rank = |group: &Group| (group.info.key == fallback) as u8;
                rank(a).cmp(&rank(b)).then(a.seen.cmp(&b.seen))
            });
        }
    }
    // 分区（用户 10-19 裁定）：本地段在上、SSH 段在下，各自按首见序；本地
    // 兜底组只在本地段内垫底（不再与 SSH 主机同场混排）。
    let (locals, hosts): (Vec<&Top>, Vec<&Top>) =
        tops.iter().partition(|top| matches!(top, Top::Local(_)));
    let mut locals: Vec<&Group> = locals
        .iter()
        .map(|top| match top {
            Top::Local(group) => group,
            Top::Host { .. } => unreachable!("partitioned to the host section"),
        })
        .collect();
    locals.sort_by(|a, b| {
        let rank = |group: &Group| (group.info.key == WORKSPACE_GROUP_KEY) as u8;
        rank(a).cmp(&rank(b)).then(a.seen.cmp(&b.seen))
    });
    let mut hosts: Vec<(&SharedString, &SharedString, Vec<&Group>, usize)> = hosts
        .iter()
        .map(|top| match top {
            Top::Host { host, destination, groups, seen } => {
                (host, destination, groups.iter().collect(), *seen)
            },
            Top::Local(_) => unreachable!("partitioned to the local section"),
        })
        .collect();
    hosts.sort_by_key(|&(_, _, _, seen)| seen);
    // 叠加用户的置顶 / 手动顺序：只重排同一容器内的组引用，行内容不变。
    let local_scope = SharedString::from(LOCAL_GROUP_SCOPE);
    let locals = ordered(&locals, &local_scope, order);
    for (host, _, groups, _) in &mut hosts {
        *groups = ordered(groups, host, order);
    }
    let mut rows = Vec::new();
    for group in &locals {
        let collapsed = collapsed.get(&group.info.key).copied().unwrap_or(false);
        rows.push(SidebarRow::GroupHeader {
            key: group.info.key.clone(),
            name: group.info.name.clone(),
            branch: group.info.branch.clone(),
            tabs: group.tabs.len(),
            collapsed,
            pinned: order.is_pinned(&local_scope, &group.info.key),
        });
        if !collapsed {
            rows.extend(group.tabs.iter().map(|&ix| SidebarRow::Tab { ix }));
        }
    }
    if hosts.is_empty() {
        return rows;
    }
    // SSH 子分区头只要有 SSH 内容就出现（纯 SSH 场景它是唯一的段折叠开关，
    // 不能随段折叠一起消失）；段间不插独立分隔行（2026-11-06 裁定），
    // 分隔由子分区头自带的 hairline 承担。
    let ssh_tabs: usize = hosts
        .iter()
        .map(|(_, _, groups, _)| groups.iter().map(|group| group.tabs.len()).sum::<usize>())
        .sum();
    rows.push(SidebarRow::SshSectionHeader { count: ssh_tabs, collapsed: ssh_section_collapsed });
    if ssh_section_collapsed {
        return rows;
    }
    for (host, destination, groups, _) in hosts {
        let host_collapsed = collapsed.get(host).copied().unwrap_or(false);
        rows.push(SidebarRow::HostHeader {
            key: host.clone(),
            name: destination.clone(),
            tabs: groups.iter().map(|group| group.tabs.len()).sum(),
            collapsed: host_collapsed,
        });
        if host_collapsed {
            continue;
        }
        for group in groups {
            let collapsed = collapsed.get(&group.info.key).copied().unwrap_or(false);
            rows.push(SidebarRow::GroupHeader {
                key: group.info.key.clone(),
                name: group.info.name.clone(),
                branch: group.info.branch.clone(),
                tabs: group.tabs.len(),
                collapsed,
                pinned: order.is_pinned(host, &group.info.key),
            });
            if !collapsed {
                rows.extend(group.tabs.iter().map(|&ix| SidebarRow::Tab { ix }));
            }
        }
    }
    rows
}

pub(super) fn row_height(row: &SidebarRow, metrics: &RowMetrics) -> f32 {
    match row {
        SidebarRow::RecentSectionHeader { .. } | SidebarRow::SshSectionHeader { .. } => {
            SECTION_HEADER_H
        },
        SidebarRow::GroupHeader { .. }
        | SidebarRow::RecentGroupHeader { .. }
        | SidebarRow::HostHeader { .. } => GROUP_HEADER_H,
        SidebarRow::Tab { .. } | SidebarRow::RecentSession(_) => sidebar_entry_height(metrics),
        SidebarRow::RecentStatus { .. } => GROUP_HEADER_H,
    }
}

/// n 行总高：间距只在行之间，末行后不留（与旧均匀版 `rows_h` 同口径）。
pub(super) fn rows_total_height(heights: &[f32], gap: f32) -> f32 {
    if heights.is_empty() {
        0.0
    } else {
        heights.iter().sum::<f32>() + gap * (heights.len() - 1) as f32
    }
}

/// 从 `start` 行起连续几行放得进视口。窗口长度必须按起始行现算：行高不均，
/// 同样行数在两条 26px 的头相邻处（「SSH 主机」子分区头接主机头）放得下、
/// 在纯条目区就放不下，拿那儿的行数套每个位置会让末位窗口伸出视口
/// （2026-11-28 报：滚到底最后一行被裁）。放不下一行就是 0，**绝不**退成一行；未量到高度（<= 1px）先展示到
/// 末尾，折叠动画的裁剪高度绝不写回窗口——否则混合行高下同样会把列表锁死
/// 成零行。
pub(super) fn rows_fit_from(heights: &[f32], start: usize, avail_h: f32, gap: f32) -> usize {
    if avail_h <= 1.0 {
        return heights.len().saturating_sub(start);
    }
    let mut total = 0.0;
    let mut show = 0;
    for height in &heights[start.min(heights.len())..] {
        let next = if show == 0 { *height } else { total + gap + height };
        if next > avail_h + 0.5 {
            break;
        }
        total = next;
        show += 1;
    }
    show
}

/// 以 `end` 行收尾、往前连续几行放得进视口：末位滚动位置底部对齐（恰好
/// 露出放得下的尾部），也是 reveal 把某行贴到窗口底时的换算。
pub(super) fn rows_fit_ending_at(heights: &[f32], end: usize, avail_h: f32, gap: f32) -> usize {
    let Some(last) = heights.len().checked_sub(1) else {
        return 0;
    };
    let end = end.min(last);
    if avail_h <= 1.0 {
        return end + 1;
    }
    let mut total = 0.0;
    let mut count = 0;
    for height in heights[..=end].iter().rev() {
        let next = if count == 0 { *height } else { total + gap + height };
        if next > avail_h + 0.5 {
            break;
        }
        total = next;
        count += 1;
    }
    count
}

/// 每行顶边的前缀偏移（含行间 gap）；第 0 行为 0。thumb 换算与 reveal 共用。
pub(super) fn row_top_offsets(heights: &[f32], gap: f32) -> Vec<f32> {
    let mut offsets = Vec::with_capacity(heights.len());
    let mut top = 0.0;
    for height in heights {
        offsets.push(top);
        top += height + gap;
    }
    offsets
}

pub(super) fn max_row_scroll(len: usize, show: usize) -> usize {
    len.saturating_sub(show)
}

pub(super) fn clamp_row_scroll(scroll: usize, max: usize) -> usize {
    scroll.min(max)
}

pub(super) fn row_index_visible(ix: usize, scroll: usize, show: usize) -> bool {
    show > 0 && ix >= scroll && ix < scroll + show
}

/// 激活行滚进窗口：在窗口上方对齐窗口顶，在下方贴到窗口底（从该行往前
/// 放得下几行，窗口顶就落在那几行的首行——与末位底部对齐同一口径）。
pub(super) fn reveal_row(
    row_ix: usize,
    scroll: usize,
    heights: &[f32],
    avail_h: f32,
    gap: f32,
) -> usize {
    let show = rows_fit_from(heights, scroll, avail_h, gap);
    if show == 0 {
        return 0;
    }
    if row_ix < scroll {
        row_ix
    } else if row_ix >= scroll + show {
        match rows_fit_ending_at(heights, row_ix, avail_h, gap) {
            0 => row_ix,
            fit => row_ix + 1 - fit,
        }
    } else {
        scroll
    }
}

/// 条目副行文本：`摘要 · 14:05`。无任务标题时摘要回落「新会话」；非终端
/// tab 没有创建时刻，只剩摘要本身。
pub(super) fn task_subline_label(
    summary: Option<&str>,
    spawned_at: Option<std::time::SystemTime>,
    fallback: &str,
) -> String {
    let clock = spawned_at.map(|at| {
        chrono::DateTime::<chrono::Utc>::from(at)
            .with_timezone(&chrono::Local)
            .format("%H:%M")
            .to_string()
    });
    match (summary, clock) {
        (Some(summary), Some(clock)) => format!("{summary} · {clock}"),
        (Some(summary), None) => summary.to_owned(),
        (None, Some(clock)) => format!("{fallback} · {clock}"),
        (None, None) => fallback.to_owned(),
    }
}

impl NebulaWorkspace {
    /// 行高派生输入（密度 + 当前界面字号）。
    pub(super) fn row_metrics(&self, cx: &App) -> RowMetrics {
        let label_px = cx
            .try_global::<crate::gpui_shell::config::Settings>()
            .map(|settings| settings.ui_font_size_px)
            .unwrap_or(15.0);
        RowMetrics::new(self.density, label_px)
    }

    /// 组键解析：cwd 首次出现时向上找一次 git 仓库根（纯 stat 链，与右键
    /// 菜单 `git_repository_root` 同一判据），此后每个提示符重读一次
    /// `.git/HEAD` 刷新分支（checkout 会换支）。根与分支都进缓存，render
    /// 只查内存。只允许在事件路径调用——render 需要时只查
    /// [`Self::project_group_cache`]。
    pub(super) fn resolve_project_group(
        &mut self,
        view: &gpui::Entity<crate::gpui_shell::terminal::view::TerminalView>,
        cx: &App,
    ) {
        let view = view.read(cx);
        if view.ssh_destination.is_some() {
            // SSH pane 不走本地缓存链：远端组键由 render 路径的 `ssh_group_info`
            // 从集成上报根/远端 cwd 派生，远端身份探测（rev-parse 补位）在
            // `refresh_remote_project` 的同一条事件沿上独立进行。
            return;
        }
        let cwd = view.cwd.as_str();
        if !groupable_cwd(cwd) {
            return;
        }
        // WSL 来宾自有路径（`/home/…`）：宿主读不到 `.git`，根与分支都由来宾
        // `rev-parse` 探测（`probe_wsl_group_head`，同一条事件沿）落地。这里只
        // 保证缓存有占位——首帧以 cwd 自身成组，探测落地后并到仓库根；不走下面
        // 的宿主 `.git/HEAD` 重读，那会把探测到的分支每轮冲成 `None`。
        if super::task_groups_wsl::guest_location(view.wsl_distro(), cwd).is_some() {
            self.project_group_cache.entry(cwd.to_owned()).or_insert_with(|| LocalProject {
                root: SharedString::from(cwd.to_owned()),
                branch: None,
            });
            return;
        }
        // 已有条目：根的向上探测只在首见时做一次（深目录无仓库时那条 stat 链
        // 不便宜），分支却可能被 checkout 换掉——逐次重读一次 `.git/HEAD`，
        // 一次文件读的量级，换来 fish 等无集成嵌套 shell 里 chip 不停在旧支。
        if let Some(entry) = self.project_group_cache.get_mut(cwd) {
            let root = std::path::PathBuf::from(entry.root.as_ref());
            entry.branch = crate::display::side_panel::git_head_branch(&root)
                .map(|branch| SharedString::from(branch));
            return;
        }
        // WSL automount（`/mnt/<盘>/…`）与宿主盘是同一工作树：折回
        // `X:\…` 再探测，让 WSL 里的 tab 与本地 tab 归同一组。
        let normalized = host_group_path(cwd);
        let key = if Path::new(&normalized).is_absolute() {
            crate::display::side_panel::git_repository_root(Path::new(&normalized))
                .map(|root| root.to_string_lossy().into_owned())
                .unwrap_or(normalized)
        } else {
            // 来宾自有路径（`/home/…`）：宿主读不到，不探测 git 根，以自身成组。
            normalized
        };
        let branch = crate::display::side_panel::git_head_branch(Path::new(&key));
        let entry =
            LocalProject { root: SharedString::from(key), branch: branch.map(SharedString::from) };
        self.project_group_cache.insert(cwd.to_owned(), entry);
    }

    /// 折叠/展开 SSH 段（用户 10-19 裁定：「SSH 主机」子分区头收起全部主机
    /// 块，与「当前任务」总折叠、项目组折叠同一交互模式）。折叠即时生效，
    /// 行数变化后就地钳制滚动窗口（同 `toggle_tree_tabs_section`）。
    pub(super) fn toggle_ssh_section(&mut self, cx: &mut gpui::Context<Self>) {
        self.ssh_section_collapsed = !self.ssh_section_collapsed;
        // 行移位，菜单锚定的那一行不在原处了。
        self.tab_menu = None;
        self.clamp_rows_after_group_toggle(cx);
        cx.notify();
    }

    /// 单个 tab 的分组归属（render 路径，纯内存读）。缓存未命中时先用 cwd
    /// 自身成组——显示名恰是目录名，git 根解析回填后子目录自然并组。
    pub(super) fn tab_group_info(&self, ix: usize, cx: &App) -> TabGroupInfo {
        let workspace = || TabGroupInfo {
            host: None,
            key: WORKSPACE_GROUP_KEY.into(),
            name: WORKSPACE_GROUP_KEY.into(),
            branch: None,
        };
        let Some(view) = self.tabs.get(ix).and_then(super::WorkspaceTab::focused_view) else {
            return workspace();
        };
        let view = view.read(cx);
        if let Some(destination) = view.ssh_destination.as_deref() {
            return super::task_groups_ssh::ssh_group_info(
                destination,
                &view,
                self.remote_git.project(view.pane_id),
                &self.ssh_group_heads.branches,
            );
        }
        let cwd = view.cwd.as_str();
        if !groupable_cwd(cwd) {
            return workspace();
        }
        // 分组与分支 chip 都从 cwd 派生的缓存里读；标题协议的分支不再上
        // chip——它在无集成嵌套 shell（fish 等）里是旧仓库的遗物。
        let entry = self.project_group_cache.get(cwd);
        let key = entry
            .map(|entry| entry.root.clone())
            .unwrap_or_else(|| SharedString::from(host_group_path(cwd)));
        let name = Path::new(key.as_ref())
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| key.to_string());
        let branch = entry.and_then(|entry| entry.branch.clone());
        TabGroupInfo { host: None, key, name: name.into(), branch }
    }

    /// 本帧的侧栏行模型。O(n·log n)（n = 本窗口 tab 数），所有输入都在内存。
    pub(super) fn sidebar_rows(&self, cx: &App) -> Vec<SidebarRow> {
        let infos: Vec<TabGroupInfo> =
            (0..self.tabs.len()).map(|ix| self.tab_group_info(ix, cx)).collect();
        grouped_rows_with_order(
            &infos,
            &self.sidebar_groups.collapsed,
            self.ssh_section_collapsed,
            &self.sidebar_groups.order,
        )
    }

    /// 统一侧栏列表的行模型：当前任务的组头与条目、「最近任务」分区的分区头
    /// 与条目展开成**一个**序列，由单一窗口化滚动容器消费。分区折叠只是行数
    /// 变化，不再有独立的动画槽位。两个例外都不进列表、由侧栏根钉住：
    /// 「当前任务」分区头钉在滚动区**上方**（用户 2026-12-08 裁定：列表滚动
    /// 后右侧 +/⋯ 仍留在原位可点）；「最近任务」**折叠时**分区头钉在滚动区
    /// **底部**（用户 10-10 裁定：收起即沉底，不占列表顶部位置）。
    pub(super) fn sidebar_list_rows(&self, cx: &App) -> Vec<SidebarRow> {
        let mut rows = Vec::new();
        if !self.tabs_section_collapsed {
            rows.extend(self.sidebar_rows(cx));
        }
        if !self.recent_sessions.is_collapsed() {
            rows.push(SidebarRow::RecentSectionHeader {
                count: self.recent_sessions.row_count(),
                collapsed: false,
            });
            rows.extend(recent_sessions::recent_sidebar_rows(
                self.recent_sessions.groups(),
                &self.sidebar_groups.collapsed,
                self.recent_sessions.is_scanning_empty(),
            ));
        }
        rows
    }

    /// 组头行：文件夹图标 + 项目名 + 分支 chip + tab 数 + 折叠箭头。
    /// 行宽必须显式像素（同 tab 行的教训：容器 overflow_hidden 下 w_full
    /// 会回落 shrink-to-fit）。SSH 主机下的项目子组不缩进（用户 10-13
    /// 裁定），与本地组同几何：箭头中心落在 [`TREE_X_L1`]。悬浮提示为共享
    /// 时钟（用户 2026-11-09 裁定）：行驻留 500ms 解锁后内容跟随指针位置，
    /// 截断 chip 上给完整分支名，行上其余位置给行级「折叠分组」默认——
    /// 两种组（本地/SSH 子组）共用本渲染。
    ///
    /// 组头同时是整组拖动的把手（用户 2026-12-08 裁定，见 [`group_drag`]）：
    /// 按下登记待命拖动，未过移动阈值就是普通点击（折叠）；计数右侧的置顶钮
    /// 按下即止冒泡，既不折叠也不起拖动。
    pub(super) fn render_group_header(
        &self,
        row_w: f32,
        row_ix: usize,
        key: &SharedString,
        name: &SharedString,
        branch: &Option<SharedString>,
        tabs: usize,
        collapsed: bool,
        pinned: bool,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let hover_bg = theme.list_hover;
        let faint = crate::gpui_shell::theme::faint_ink(cx);
        let settings = cx.try_global::<crate::gpui_shell::config::Settings>();
        let label_px = settings.map(|settings| settings.ui_font_size_px).unwrap_or(15.0);
        let chrome_family = theme.mono_font_family.clone();
        let language = crate::gpui_shell::config::ui_language(cx);
        // 量宽用的 `WindowTextSystem`（同 `sidebar_tree.rs`：上游 v2.6.6 起侧栏
        // 只收 `cx`），每个组头 build 只建一份。
        let text_system = gpui::WindowTextSystem::new(cx.text_system().clone());
        let tooltip = if collapsed {
            language.text(crate::i18n::Message::SidebarExpandGroup)
        } else {
            language.text(crate::i18n::Message::SidebarCollapseGroup)
        };
        // 兜底组（非终端 tab / cwd 未上报）显示翻译名，不是裸键字符串。
        let display_name: SharedString = if name.as_ref() == WORKSPACE_GROUP_KEY {
            language.text(crate::i18n::Message::SidebarGroupWorkspace).into()
        } else {
            name.clone()
        };
        let toggle_key = key.clone();
        let drag_key = key.clone();
        let pin_key = key.clone();
        let count: SharedString = tabs.to_string().into();
        // 项目名固定「[名称]」形态 + 浅绿前景（参考图组头）。
        let name_text: SharedString = format!("[{display_name}]").into();
        let name_selector: SharedString = format!("sidebar-group-name-{key}").into();
        let chevron_selector: SharedString = format!("sidebar-group-chevron-{key}").into();
        let branch_selector: SharedString = format!("sidebar-group-branch-{key}").into();
        let count_selector: SharedString = format!("sidebar-group-count-{key}").into();
        let pin_selector: SharedString = format!("sidebar-group-pin-{key}").into();
        let pin_hover_key = key.clone();
        // 置顶钮提示与行级默认同一套共享时钟：只换内容，不另起计时。
        let pin_label: SharedString = language
            .text(if pinned {
                crate::i18n::Message::HostsUnpin
            } else {
                crate::i18n::Message::HostsPin
            })
            .into();
        h_flex()
            .id(("sidebar-group", row_ix))
            .debug_selector(move || format!("sidebar-group-{key}"))
            .w(px(row_w))
            .h(px(GROUP_HEADER_H))
            .overflow_hidden()
            // 左内边距 8px：折叠箭头中心 16 = TREE_X_L1（组脊柱同线）。
            .pl(px(8.0))
            .pr(px(8.0))
            .gap_1()
            .items_center()
            .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL))
            .font_weight(FontWeight::NORMAL)
            .cursor_pointer()
            .text_color(muted)
            .hover(|style| style.bg(hover_bg))
            // 共享时钟（用户 2026-11-09 裁定）：行级 tooltip 是唯一计时器
            //（默认 500ms），到期后内容跟随指针位置——不在 chip 上给行级
            // 「折叠分组」默认；在本行截断 chip 上即时切完整分支名。视图
            // 观察 workspace 实体：chip 的 on_hover 翻转标志 → notify →
            // 重渲（内容闭包随帧重评，见 reactive_tooltip_with_selector）。
            .tooltip({
                let workspace = cx.entity();
                let group_key = key.clone();
                let branch_text = branch.clone();
                let label: SharedString = tooltip.into();
                let pin_label = pin_label.clone();
                move |_, cx| {
                    let observed = workspace.clone();
                    let workspace = workspace.clone();
                    let group_key = group_key.clone();
                    let branch_text = branch_text.clone();
                    let label = label.clone();
                    let pin_label = pin_label.clone();
                    tab_presentation::reactive_tooltip_with_selector(
                        &observed,
                        move |cx| {
                            let groups = &workspace.read(cx).sidebar_groups;
                            let on_key = |flag: &Option<SharedString>| {
                                flag.as_deref() == Some(group_key.as_ref())
                            };
                            match (
                                on_key(&groups.pin_hover),
                                branch_text.as_ref().filter(|_| on_key(&groups.chip_hover)),
                            ) {
                                (true, _) => (pin_label.clone(), "sidebar-group-pin-tip"),
                                (false, Some(branch)) => {
                                    (branch.clone(), "sidebar-group-branch-tip")
                                },
                                (false, None) => (label.clone(), "sidebar-group-tip"),
                            }
                        },
                        cx,
                    )
                }
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_sidebar_group(toggle_key.clone(), cx);
            }))
            // 同条目行：click 合成链路依赖视图节点的 mouse_down listener
            // 参与 bubble 派发，去掉它组头的 on_click 不会触发；组头另外从
            // 这里登记待命的整组拖动（见 `group_drag`）。
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.begin_group_drag(drag_key.clone(), event.position, cx);
                }),
            )
            // 折叠箭头固定最左槽（参考图组头第一列），不再钉在行尾。
            .child(
                h_flex()
                    .debug_selector(move || chevron_selector.to_string())
                    .w(px(GROUP_CHEVRON_SLOT_W))
                    .h_full()
                    .flex_shrink_0()
                    .items_center()
                    .child(
                        Icon::new(if collapsed {
                            IconName::ChevronRight
                        } else {
                            IconName::ChevronDown
                        })
                        .xsmall()
                        .text_color(muted),
                    ),
            )
            .child(Icon::new(IconName::Folder).xsmall().text_color(muted))
            .child(
                div()
                    .debug_selector(move || name_selector.to_string())
                    .min_w_0()
                    .max_w(px(row_w * 0.5))
                    .truncate()
                    .font_family(chrome_family)
                    .text_size(px(label_px * SIDEBAR_TITLE_SCALE))
                    .text_color(theme.success)
                    .child(name_text),
            )
            // 分支块整体在项目名右侧（间隔略大），图标与文字同一前景色。
            // chip 文本截断在 40% 行宽内，长分支读不全。共享时钟 tooltip
            //（用户 2026-11-09 裁定，取代 10-20 的零延迟 chip 提示）：行驻留
            // 500ms 解锁后内容跟随指针位置即时切换——chip 上给完整分支名，
            // 行上其余位置给行级「折叠分组」默认。实现分工：
            // - 截断的 chip 只挂 on_hover，把指针位置写进 workspace 的
            //   `sidebar_groups.chip_hover`（组键）；不挂自己的 tooltip，
            //   也就没有第二套驻留计时。
            // - 行级 tooltip（唯一计时器）按标志选内容；未截断时标志永不
            //   置位，行级默认在 chip 上照常出现（用户 10-23 裁定保持）。
            // 截断判定在 build 时算：chip 文本可用宽 = 40% 行宽 − 分支图标
            // − 图标与文本的 3px 间隔（常量都在本函数内），全文固有宽超过
            // 它才会出省略号；字体用主题默认——chip 文本不覆盖 family，
            // 继承的是 Root 主题字体。
            .when_some(branch.as_ref(), |row, branch| {
                let branch_truncated = tab_presentation::text_line_width(
                    &text_system,
                    branch,
                    gpui::font(theme.font_family.clone()),
                    px(label_px * SIDEBAR_TAG_SCALE),
                ) > px(row_w * 0.4 - GROUP_BRANCH_ICON_SIZE - 3.0);
                let chip_hover_key = key.clone();
                row.child(
                    h_flex()
                        .id(("sidebar-group-branch", row_ix))
                        .debug_selector(move || branch_selector.to_string())
                        .flex_shrink_0()
                        .ml(px(10.0))
                        .max_w(px(row_w * 0.4))
                        .gap(px(3.0))
                        .items_center()
                        .text_color(theme.warning)
                        .when(branch_truncated, |chip| {
                            chip.on_hover(cx.listener(
                                move |this, hovered: &bool, _, cx| {
                                    // 同一次 mouse-move 里两个 chip 的翻转次序
                                    // 不定（bubble 按注册逆序派发）：清零只认
                                    // 自己的键，避免后跑的 false 覆盖别的 chip
                                    // 刚写入的 true。
                                    let current = this.sidebar_groups.chip_hover.clone();
                                    let next = match (*hovered, current.as_deref()) {
                                        (true, _) => Some(chip_hover_key.clone()),
                                        (false, Some(k)) if k == chip_hover_key.as_ref() => {
                                            None
                                        }
                                        (false, _) => current,
                                    };
                                    if this.sidebar_groups.chip_hover != next {
                                        this.sidebar_groups.chip_hover = next;
                                        cx.notify();
                                    }
                                },
                            ))
                        })
                        .child(
                            Icon::new(Icon::empty())
                                .path(crate::gpui_shell::assets::nav::GIT_BRANCH)
                                .size(px(GROUP_BRANCH_ICON_SIZE))
                                .text_color(theme.warning),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(label_px * SIDEBAR_TAG_SCALE))
                                .child(branch.clone()),
                        ),
                )
            })
            // 名称/分支之后补弹性空位，计数仍靠右。
            .child(div().flex_1())
            .when(tabs > 1, |row| {
                row.child(
                    div()
                        .debug_selector(move || count_selector.to_string())
                        .flex_shrink_0()
                        .text_size(px(label_px * SIDEBAR_TAG_SCALE))
                        .text_color(faint)
                        .child(count),
                )
            })
            // 置顶钮（用户 2026-12-08 裁定）：计数右侧常驻，未置顶淡色、置顶
            // 高亮。提示与分支 chip 同一套共享时钟——只挂 on_hover 写
            // `pin_hover`，行级 tooltip 按它切「置顶 / 取消置顶」。按下即止
            // 冒泡：点击不冒泡到行（否则顺手折叠），也不在钮上起整组拖动。
            .child(
                h_flex()
                    .id(("sidebar-group-pin", row_ix))
                    .debug_selector(move || pin_selector.to_string())
                    .flex_shrink_0()
                    .ml(px(4.0))
                    .size(px(GROUP_PIN_SLOT))
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::display::UI_CORNER_RADIUS_LOGICAL))
                    .cursor_pointer()
                    .text_color(if pinned { theme.link } else { faint })
                    .hover(|style| style.bg(hover_bg).text_color(theme.foreground))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        // 清零只认自己的键（同分支 chip：同一次 mouse-move 里
                        // 多个 on_hover 的翻转次序不定）。
                        let current = this.sidebar_groups.pin_hover.clone();
                        let next = match (*hovered, current.as_deref()) {
                            (true, _) => Some(pin_hover_key.clone()),
                            (false, Some(k)) if k == pin_hover_key.as_ref() => None,
                            (false, _) => current,
                        };
                        if this.sidebar_groups.pin_hover != next {
                            this.sidebar_groups.pin_hover = next;
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_group_pin(pin_key.clone(), cx);
                    }))
                    .child(
                        Icon::new(Icon::empty())
                            .path(crate::gpui_shell::assets::nav::PIN)
                            .size(px(GROUP_PIN_ICON)),
                    ),
            )
            .into_any_element()
    }

    /// 点组头的置顶钮（用户 2026-12-08 裁定）：未置顶 → 整组浮到本段最上
    ///（多个置顶组时后点的排上面）；已置顶 → 回到原来的位置。只动显示
    /// 顺序，不动 tab 存储：行数不变，无需钳制滚动。
    pub(super) fn toggle_group_pin(&mut self, key: SharedString, cx: &mut Context<Self>) {
        let scope = group_drag::group_scope(self, &key, cx);
        self.sidebar_groups.order.toggle_pin(&scope, &key);
        cx.notify();
    }

    /// 折叠/展开一个项目分组。组行数随之变化，就地精确钳制滚动窗口。
    pub(super) fn toggle_sidebar_group(&mut self, key: SharedString, cx: &mut Context<Self>) {
        let collapsed = self.sidebar_groups.collapsed.entry(key).or_insert(false);
        *collapsed = !*collapsed;
        // 行移位，右键菜单锚定的那一行不在原处了（同 `toggle_tabs_section`）。
        self.tab_menu = None;
        self.clamp_rows_after_group_toggle(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(key: &str) -> TabGroupInfo {
        TabGroupInfo { host: None, key: key.into(), name: key.into(), branch: None }
    }

    fn host_info(destination: &str, path: &str) -> TabGroupInfo {
        let key = format!("{HOST_PREFIX}{destination}{SEP}{path}");
        TabGroupInfo {
            host: Some(destination.into()),
            name: Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_owned())
                .into(),
            key: key.into(),
            branch: None,
        }
    }

    /// 测试侧的键构造捷径（与 task_groups_ssh 的拼接同式）。
    const HOST_PREFIX: &str = "ssh:";
    const SEP: char = '|';

    #[test]
    fn unix_style_cwds_are_groupable_and_mounted_drives_fold_to_host_paths() {
        // WSL/fish 经 OSC 7 上报的 Unix 路径必须能成组（is_absolute 在
        // Windows 上对 `/…` 判 false，不能作为唯一判据）。
        assert!(groupable_cwd("/mnt/d/src/pebrel"));
        assert!(groupable_cwd("/home/user/proj"));
        assert!(groupable_cwd(r"D:\src\pebrel"));
        assert!(!groupable_cwd(""));
        assert!(!groupable_cwd("  "));
        assert!(!groupable_cwd("relative/junk"));
        // automount 折回宿主路径：盘符大写、分隔符反转，与本地 tab 的
        // cwd（`D:\…`）产生同一个组键。Cygwin 的 /cygdrive 挂载同规则。
        assert_eq!(host_group_path("/mnt/d/src/pebrel"), r"D:\src\pebrel");
        assert_eq!(host_group_path("/mnt/C/"), r"C:\");
        assert_eq!(host_group_path("/cygdrive/d/gopath/src/pebrel"), r"D:\gopath\src\pebrel");
        assert_eq!(host_group_path("/cygdrive/c"), r"C:\");
        // 非「单盘符首段」不是 automount，原样保留。
        assert_eq!(host_group_path("/mnt/share/file"), "/mnt/share/file");
        assert_eq!(host_group_path("/home/user/proj"), "/home/user/proj");
        assert_eq!(host_group_path(r"D:\x"), r"D:\x");
    }

    #[test]
    fn same_key_tabs_share_one_group_in_vec_order() {
        let infos = [info("D:/repo"), info("D:/other"), info("D:/repo")];
        let rows = grouped_rows(&infos, &HashMap::new(), false);
        assert_eq!(
            rows,
            vec![
                SidebarRow::GroupHeader {
                    key: "D:/repo".into(),
                    name: "D:/repo".into(),
                    branch: None,
                    tabs: 2,
                    collapsed: false,
                    pinned: false,
                },
                SidebarRow::Tab { ix: 0 },
                SidebarRow::Tab { ix: 2 },
                SidebarRow::GroupHeader {
                    key: "D:/other".into(),
                    name: "D:/other".into(),
                    branch: None,
                    tabs: 1,
                    collapsed: false,
                    pinned: false,
                },
                SidebarRow::Tab { ix: 1 },
            ]
        );
    }

    /// SSH 主机的两级呈现：主机头承载全部计数，项目子组各带
    /// 自己的条目；同一主机的子组之间保持首见序。本地段在上、SSH 段在
    /// 下（用户 10-19 裁定），两段之间出分隔行 + 「SSH 主机」子分区头。
    #[test]
    fn ssh_tabs_nest_under_one_host_header_with_project_subgroups() {
        let infos = [
            host_info("build@10.0.0.7", "/srv/work/pebrel"),
            host_info("build@10.0.0.7", "/srv/work/pebrel"),
            host_info("build@10.0.0.7", "/home/user/other"),
            info("D:/local"),
        ];
        let rows = grouped_rows(&infos, &HashMap::new(), false);
        assert_eq!(
            rows,
            vec![
                // 本地段先出（首见序：本地组首见在 SSH 之后也照样在上）。
                SidebarRow::GroupHeader {
                    key: "D:/local".into(),
                    name: "D:/local".into(),
                    branch: None,
                    tabs: 1,
                    collapsed: false,
                    pinned: false,
                },
                SidebarRow::Tab { ix: 3 },
                SidebarRow::SshSectionHeader { count: 3, collapsed: false },
                SidebarRow::HostHeader {
                    key: "ssh:build@10.0.0.7".into(),
                    name: "build@10.0.0.7".into(),
                    tabs: 3,
                    collapsed: false
                },
                SidebarRow::GroupHeader {
                    key: "ssh:build@10.0.0.7|/srv/work/pebrel".into(),
                    name: "pebrel".into(),
                    branch: None,
                    tabs: 2,
                    collapsed: false,
                    pinned: false,
                },
                SidebarRow::Tab { ix: 0 },
                SidebarRow::Tab { ix: 1 },
                SidebarRow::GroupHeader {
                    key: "ssh:build@10.0.0.7|/home/user/other".into(),
                    name: "other".into(),
                    branch: None,
                    tabs: 1,
                    collapsed: false,
                    pinned: false,
                },
                SidebarRow::Tab { ix: 2 },
            ]
        );
    }

    /// 主机折叠只剩主机头；子组折叠只留子组头——两级共用同一张折叠表，
    /// 键前缀隔离。纯 SSH 场景无分隔行（本地段空），子分区头仍在（它是
    /// 唯一的段折叠开关，不能随段折叠一起消失）。
    #[test]
    fn host_and_subgroup_collapse_independently() {
        let infos = [
            host_info("build@10.0.0.7", "/srv/pebrel"),
            host_info("build@10.0.0.7", "/home/other"),
        ];
        let host_collapsed = HashMap::from([("ssh:build@10.0.0.7".to_string().into(), true)]);
        assert_eq!(
            grouped_rows(&infos, &host_collapsed, false),
            vec![
                SidebarRow::SshSectionHeader { count: 2, collapsed: false },
                SidebarRow::HostHeader {
                    key: "ssh:build@10.0.0.7".into(),
                    name: "build@10.0.0.7".into(),
                    tabs: 2,
                    collapsed: true
                }
            ]
        );
        let subgroup_collapsed =
            HashMap::from([("ssh:build@10.0.0.7|/srv/pebrel".to_string().into(), true)]);
        let rows = grouped_rows(&infos, &subgroup_collapsed, false);
        assert_eq!(
            rows,
            vec![
                SidebarRow::SshSectionHeader { count: 2, collapsed: false },
                SidebarRow::HostHeader {
                    key: "ssh:build@10.0.0.7".into(),
                    name: "build@10.0.0.7".into(),
                    tabs: 2,
                    collapsed: false
                },
                SidebarRow::GroupHeader {
                    key: "ssh:build@10.0.0.7|/srv/pebrel".into(),
                    name: "pebrel".into(),
                    branch: None,
                    tabs: 1,
                    collapsed: true,
                    pinned: false,
                },
                SidebarRow::GroupHeader {
                    key: "ssh:build@10.0.0.7|/home/other".into(),
                    name: "other".into(),
                    branch: None,
                    tabs: 1,
                    collapsed: false,
                    pinned: false,
                },
                SidebarRow::Tab { ix: 1 },
            ]
        );
    }

    /// 分区语义（用户 10-19 裁定）：本地组在上、SSH 主机在下，段间只有
    /// 子分区头（独立分隔行已撤，2026-11-06）；本地兜底组垫**本地段**底
    /// （不再与 SSH 主机同场混排）；主机内的兜底子组（cwd 未知）垫在主机
    /// 内底部。
    #[test]
    fn locals_precede_ssh_hosts_and_fallbacks_sink() {
        let infos = [
            info(WORKSPACE_GROUP_KEY),
            info("D:/local"),
            host_info("build@10.0.0.7", "workspace"),
            host_info("build@10.0.0.7", "/srv/pebrel"),
        ];
        let rows = grouped_rows(&infos, &HashMap::new(), false);
        let kinds: Vec<String> = rows
            .iter()
            .map(|row| match row {
                SidebarRow::HostHeader { key, .. } => format!("host:{key}"),
                SidebarRow::GroupHeader { key, .. } => format!("group:{key}"),
                SidebarRow::Tab { ix } => format!("tab{ix}"),
                SidebarRow::SshSectionHeader { .. } => "ssh-section".to_owned(),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                // 本地段：普通组按首见序在前，兜底组垫本地段底。
                "group:D:/local".to_owned(),
                "tab1".to_owned(),
                format!("group:{WORKSPACE_GROUP_KEY}"),
                "tab0".to_owned(),
                // 两段都非空 → 「SSH 主机」子分区头。
                "ssh-section".to_owned(),
                "host:ssh:build@10.0.0.7".to_owned(),
                // 主机内：项目子组在前，兜底子组（cwd 未知）垫底。
                "group:ssh:build@10.0.0.7|/srv/pebrel".to_owned(),
                "tab3".to_owned(),
                "group:ssh:build@10.0.0.7|workspace".to_owned(),
                "tab2".to_owned(),
            ]
        );
    }

    /// 首见序排序：组顺序就是 `infos` 中首次出现的顺序（≈ 每个项目第一个
    /// tab 的创建顺序），兜底组恒垫底。首开序打点已随 10-19 分区裁定退役。
    #[test]
    fn groups_follow_first_seen_order_and_workspace_stays_last() {
        let infos = [info(WORKSPACE_GROUP_KEY), info("D:/a"), info("D:/b")];
        let rows = grouped_rows(&infos, &HashMap::new(), false);
        let keys: Vec<&SharedString> = rows
            .iter()
            .filter_map(|row| match row {
                SidebarRow::GroupHeader { key, .. } => Some(key),
                _ => None,
            })
            .collect();
        let (a, b, ws): (SharedString, SharedString, SharedString) =
            ("D:/a".into(), "D:/b".into(), WORKSPACE_GROUP_KEY.into());
        // 首见序 a → b；兜底组恒垫底。
        assert_eq!(keys, vec![&a, &b, &ws]);
        // 首见序即输入序：无任何打点/重排输入，git 根解析前的临时组同样
        // 按首见序就位（旧「未打点垫后」概念随打点一起消亡）。
        let infos = [info("D:/b"), info("D:/tmp"), info("D:/a")];
        let rows = grouped_rows(&infos, &HashMap::new(), false);
        let keys: Vec<String> = rows
            .iter()
            .filter_map(|row| match row {
                SidebarRow::GroupHeader { key, .. } => Some(key.to_string()),
                _ => None,
            })
            .collect();
        assert_eq!(keys, vec!["D:/b".to_string(), "D:/tmp".to_string(), "D:/a".to_string()]);
    }

    /// SSH 段折叠只留子分区头（主机块整体收起）；展开恢复。纯本地输入
    /// 不产出任何 SSH 段元素。
    #[test]
    fn ssh_section_collapse_keeps_only_its_header_and_locals_have_none() {
        // （段间独立分隔行已撤，2026-11-06：两段相邻处只剩本分区头。）
        let infos = [
            info("D:/local"),
            host_info("build@10.0.0.7", "/srv/pebrel"),
            host_info("other@host", "/srv/other"),
        ];
        let rows = grouped_rows(&infos, &HashMap::new(), true);
        let kinds: Vec<String> = rows
            .iter()
            .map(|row| match row {
                SidebarRow::GroupHeader { key, .. } => format!("group:{key}"),
                SidebarRow::Tab { ix } => format!("tab{ix}"),
                SidebarRow::SshSectionHeader { .. } => "ssh-section".to_owned(),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(
            kinds,
            vec!["group:D:/local".to_owned(), "tab0".to_owned(), "ssh-section".to_owned()]
        );
        // 纯本地：无子分区头。
        let local_only = [info("D:/a"), info("D:/b")];
        let rows = grouped_rows(&local_only, &HashMap::new(), false);
        assert!(rows.iter().all(|row| !matches!(row, SidebarRow::SshSectionHeader { .. })));
    }

    #[test]
    fn collapsed_group_keeps_only_its_header() {
        let infos = [info("D:/repo"), info("D:/repo")];
        let collapsed = HashMap::from([("D:/repo".to_string().into(), true)]);
        let rows = grouped_rows(&infos, &collapsed, false);
        assert_eq!(
            rows,
            vec![SidebarRow::GroupHeader {
                key: "D:/repo".into(),
                name: "D:/repo".into(),
                branch: None,
                tabs: 2,
                collapsed: true,
                pinned: false,
            }]
        );
    }

    #[test]
    fn first_branch_seen_wins_for_the_group_chip() {
        let mut first = info("D:/repo");
        first.branch = Some("main".into());
        let mut second = info("D:/repo");
        second.branch = Some("dev".into());
        let rows = grouped_rows(&[first, second], &HashMap::new(), false);
        match &rows[0] {
            SidebarRow::GroupHeader { branch, .. } => {
                assert_eq!(branch.as_deref(), Some("main"));
            },
            other => panic!("expected a group header, got {other:?}"),
        }
    }

    #[test]
    fn mixed_pitch_window_fits_whole_rows_only() {
        let heights = [26.0, 46.0, 46.0, 26.0, 46.0];
        let gap = 4.0;
        // 26+4+46+4+46 = 126 > 100；前三行 26+4+46+4+26 = 106 > 100；前二 76 <= 100。
        assert_eq!(rows_fit_from(&heights, 0, 100.0, gap), 2);
        // 从第 2 行起：46+4+26 = 76 <= 100，再加 46 = 126 > 100。
        assert_eq!(rows_fit_from(&heights, 2, 100.0, gap), 2);
        // 以末行收尾往前数：46+4+26 = 76 <= 100，再往前一行 46 = 126 > 100。
        assert_eq!(rows_fit_ending_at(&heights, heights.len() - 1, 100.0, gap), 2);
        // 未量到高度先全显；空列表为 0。
        assert_eq!(rows_fit_from(&heights, 0, 0.0, gap), 5);
        assert_eq!(rows_fit_from(&heights, 2, 0.0, gap), 3);
        assert_eq!(rows_fit_from(&[], 0, 100.0, gap), 0);
        assert_eq!(rows_fit_ending_at(&[], 0, 100.0, gap), 0);
        // 退化视口（矮于末行）：末行自己都放不下就是 0。
        assert_eq!(rows_fit_from(&[64.0, 64.0], 0, 30.0, 8.0), 0);
        assert_eq!(rows_fit_ending_at(&[64.0, 64.0], 1, 30.0, 8.0), 0);
    }

    #[test]
    fn every_scroll_position_shows_whole_rows_that_fit() {
        // 分区头 + 组头（26px）之后全是条目（64px）：从顶部数能放 12 行，
        // 纯条目窗口只放得下 11 行——窗口长度必须按起始行现算，末位底部对齐
        // （2026-11-28 报：滚到底最后一行被列表底边裁掉）。
        let mut heights = vec![26.0, 26.0];
        heights.extend(std::iter::repeat_n(64.0, 20));
        let gap = 8.0;
        let avail = 818.0;
        let tail = rows_fit_ending_at(&heights, heights.len() - 1, avail, gap);
        assert_eq!(tail, 11, "11 entries (784px) fit, 12 (856px) do not");
        let max = max_row_scroll(heights.len(), tail);
        for scroll in 0..=max {
            let show = rows_fit_from(&heights, scroll, avail, gap);
            assert!(
                rows_total_height(&heights[scroll..scroll + show], gap) <= avail + 0.5,
                "window at {scroll} overflows the viewport"
            );
        }
        // 顶部窗口不缩水：两条 26px 的头让它比纯条目窗口多放一行。
        assert_eq!(rows_fit_from(&heights, 0, avail, gap), 12);
        // 末位窗口恰好收在最后一行。
        assert_eq!(max + rows_fit_from(&heights, max, avail, gap), heights.len());
    }

    #[test]
    fn top_offsets_include_inter_row_gaps_only() {
        let offsets = row_top_offsets(&[26.0, 46.0], 4.0);
        assert_eq!(offsets, vec![0.0, 30.0]);
        assert_eq!(rows_total_height(&[26.0, 46.0], 4.0), 76.0);
        assert_eq!(rows_total_height(&[], 4.0), 0.0);
    }

    #[test]
    fn reveal_and_clamp_follow_row_indices() {
        let heights = [46.0; 5];
        let gap = 4.0;
        // 均匀行高：视口恰好放两行（96px），三行 146px 放不下。
        let avail = 100.0;
        assert_eq!(max_row_scroll(5, 2), 3);
        assert_eq!(clamp_row_scroll(9, 3), 3);
        assert!(!row_index_visible(0, 2, 2));
        assert!(row_index_visible(3, 2, 2));
        assert_eq!(reveal_row(0, 2, &heights, avail, gap), 0);
        assert_eq!(reveal_row(2, 2, &heights, avail, gap), 2);
        assert_eq!(reveal_row(4, 0, &heights, avail, gap), 3);
        // 变行高：视口放得下两条条目（64+8+64 = 136）放不下三条（208）；
        // 从第 2 行起的窗口是 [2, 4)，揭示第 4 行时贴窗口底 → 顶落在第 3 行。
        let mixed = [26.0, 26.0, 64.0, 64.0, 64.0];
        assert_eq!(reveal_row(4, 2, &mixed, 150.0, 8.0), 3);
    }

    /// 组头 + 两条任务：「当前任务」分区头钉在列表外，组头就是列表首行。
    fn guide_rows() -> Vec<SidebarRow> {
        vec![
            SidebarRow::GroupHeader {
                key: "D:/repo".into(),
                name: "D:/repo".into(),
                branch: None,
                tabs: 2,
                collapsed: false,
                pinned: false,
            },
            SidebarRow::Tab { ix: 0 },
            SidebarRow::Tab { ix: 1 },
        ]
    }

    #[test]
    fn tree_guides_form_two_levels_of_elbows() {
        let metrics = RowMetrics::new(DensityName::Standard, 15.0);
        let rows = guide_rows();
        let heights: Vec<f32> = rows.iter().map(|row| row_height(row, &metrics)).collect();
        let offsets = row_top_offsets(&heights, 8.0);
        let entry_h = sidebar_entry_height(&metrics);
        let line_h = subline_line_height(&metrics);
        let elbow_dy = headline_band(&metrics) * 0.5;
        let summary_dy = entry_h - 2.0 - 2.0 * line_h + line_h * 0.5;
        let guides = tree_guides(&rows, &offsets, 0.0, f32::INFINITY, &metrics);
        let find = |kind: &str, tag: usize| {
            guides
                .iter()
                .find(|guide| guide.kind == kind && guide.tag == tag)
                .unwrap_or_else(|| panic!("missing {kind} guide"))
        };
        // 一级竖线：组头中心 → 末子任务肘形（└ 收口），粗 2px。
        let l1 = find("l1", 0);
        assert_eq!(l1.bounds.0, TREE_X_L1);
        assert_eq!(l1.bounds.2, GUIDE_THICKNESS);
        assert_eq!(l1.bounds.1, offsets[0] + GROUP_HEADER_H * 0.5);
        assert_eq!(l1.bounds.1 + l1.bounds.3, offsets[2] + elbow_dy);
        // 任务肘形：横臂从一级竖线指向图标列左缘前 4px（用户 10-19 裁定：
        // 与摘要肘形同一呼吸间距，不再贴住图标）。
        assert_eq!(guides.iter().filter(|g| g.kind == "elbow").count(), 2);
        let elbow0 = find("elbow", 0);
        assert_eq!(elbow0.bounds.0, TREE_X_L1);
        assert_eq!(elbow0.bounds.2, tree_icon_left() - 4.0 - TREE_X_L1);
        assert_eq!(elbow0.bounds.3, GUIDE_THICKNESS);
        assert_eq!(elbow0.bounds.1 + GUIDE_THICKNESS * 0.5, offsets[1] + elbow_dy);
        // 摘要悬挂竖线：任务肘形交点 → 摘要肘形；摘要肘形横臂指向摘要首行
        // （终点在摘要文字左缘左侧 4px）。
        assert_eq!(guides.iter().filter(|g| g.kind == "sumv").count(), 2);
        assert_eq!(guides.iter().filter(|g| g.kind == "sume").count(), 2);
        let sumv0 = find("sumv", 0);
        assert_eq!(sumv0.bounds.0, TREE_X_L2);
        assert_eq!(sumv0.bounds.1, offsets[1] + elbow_dy);
        assert_eq!(sumv0.bounds.1 + sumv0.bounds.3, offsets[1] + summary_dy);
        let sume0 = find("sume", 0);
        assert_eq!(sume0.bounds.0, TREE_X_L2);
        assert_eq!(sume0.bounds.2, tree_text_left() - 4.0 - TREE_X_L2);
        assert_eq!(sume0.bounds.1 + GUIDE_THICKNESS * 0.5, offsets[1] + summary_dy);
    }

    #[test]
    fn tree_guides_clip_to_the_viewport_and_skip_collapsed_groups() {
        let metrics = RowMetrics::new(DensityName::Standard, 15.0);
        let rows = guide_rows();
        let heights: Vec<f32> = rows.iter().map(|row| row_height(row, &metrics)).collect();
        let offsets = row_top_offsets(&heights, 8.0);
        // 视口只露出一级竖线的前 5px：底被夹到视口高，仍存在。竖线顶在
        // offsets[0]+13=13（组头半高 13）、底在末子肘形 121，视口 60 →
        // 段 [13, 60]。
        let tiny = tree_guides(&rows, &offsets, 0.0, 60.0, &metrics);
        let l1 = tiny.iter().find(|guide| guide.kind == "l1").expect("clipped l1");
        assert_eq!(l1.bounds.1, 13.0);
        assert_eq!(l1.bounds.1 + l1.bounds.3, 60.0);
        // 组头滚出窗口（first_visible_top 下移）：竖线顶按视口夹取，不出现
        // 负坐标段。
        let scrolled = tree_guides(&rows, &offsets, offsets[1], f32::INFINITY, &metrics);
        assert!(scrolled.iter().all(|guide| guide.bounds.1 >= 0.0));
        // 折叠组没有子行 → 不产出任何线段。
        let mut collapsed_rows = guide_rows();
        collapsed_rows.truncate(1);
        collapsed_rows[0] = SidebarRow::GroupHeader {
            key: "D:/repo".into(),
            name: "D:/repo".into(),
            branch: None,
            tabs: 2,
            collapsed: true,
            pinned: false,
        };
        let collapsed_heights: Vec<f32> =
            collapsed_rows.iter().map(|row| row_height(row, &metrics)).collect();
        let collapsed_offsets = row_top_offsets(&collapsed_heights, 8.0);
        assert!(
            tree_guides(&collapsed_rows, &collapsed_offsets, 0.0, f32::INFINITY, &metrics)
                .is_empty()
        );
    }
    /// SSH 主机块的树线：主机头是纯容器行，不产出主机级线段（hostv/hoste
    /// 已按用户 10-13 裁定移除——横臂终点压住子组折叠箭头槽）；子组也不
    /// 缩进，任务肘形与本地组同几何产出；主机折叠后整块无线段（行模型已
    /// 无子行）。
    #[test]
    fn tree_guides_skip_host_headers_but_keep_nested_project_elbows() {
        let metrics = RowMetrics::new(DensityName::Standard, 15.0);
        let rows = vec![
            SidebarRow::HostHeader {
                key: "ssh:build@10.0.0.7".into(),
                name: "build@10.0.0.7".into(),
                tabs: 2,
                collapsed: false,
            },
            SidebarRow::GroupHeader {
                key: "ssh:build@10.0.0.7|/srv/pebrel".into(),
                name: "pebrel".into(),
                branch: None,
                tabs: 2,
                collapsed: false,
                pinned: false,
            },
            SidebarRow::Tab { ix: 0 },
            SidebarRow::Tab { ix: 1 },
        ];
        let heights: Vec<f32> = rows.iter().map(|row| row_height(row, &metrics)).collect();
        let offsets = row_top_offsets(&heights, 8.0);
        let guides = tree_guides(&rows, &offsets, 0.0, f32::INFINITY, &metrics);
        // 主机级线段不存在；主机头的存在也不吞掉子组线段。
        assert!(
            guides.iter().all(|guide| guide.kind != "hostv" && guide.kind != "hoste"),
            "host-level guides were removed by the 10-13 ruling"
        );
        // 子组不缩进：l1 / 任务肘形 / 摘要线全部落在本地档位；肘形终点
        // 同样留 4px 呼吸（10-19 裁定与本地组一致）。
        let l1 = guides.iter().find(|g| g.kind == "l1").unwrap();
        assert_eq!(l1.bounds.0, TREE_X_L1);
        let elbow0 = guides.iter().find(|g| g.kind == "elbow" && g.tag == 0).unwrap();
        assert_eq!(elbow0.bounds.0, TREE_X_L1);
        assert_eq!(elbow0.bounds.0 + elbow0.bounds.2, tree_icon_left() - 4.0);
        let sumv0 = guides.iter().find(|g| g.kind == "sumv" && g.tag == 0).unwrap();
        assert_eq!(sumv0.bounds.0, TREE_X_L2);
        // 主机折叠：整块不产线段。
        let mut collapsed = rows.clone();
        collapsed.truncate(1);
        collapsed[0] = SidebarRow::HostHeader {
            key: "ssh:build@10.0.0.7".into(),
            name: "build@10.0.0.7".into(),
            tabs: 2,
            collapsed: true,
        };
        let collapsed_heights: Vec<f32> =
            collapsed.iter().map(|row| row_height(row, &metrics)).collect();
        let collapsed_offsets = row_top_offsets(&collapsed_heights, 8.0);
        assert!(
            tree_guides(&collapsed, &collapsed_offsets, 0.0, f32::INFINITY, &metrics).is_empty()
        );
    }

    // 置顶 / 手动顺序（用户 2026-12-08 裁定）：本文件已近 2000 行防灾上限，
    // 用例放子模块文件。
    mod order_tests;
}
