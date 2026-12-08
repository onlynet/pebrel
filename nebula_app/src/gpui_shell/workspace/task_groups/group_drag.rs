//! 侧栏整组拖动（用户 2026-12-08 裁定；fork 独占）。
//!
//! 只有「项目/分支」组头是拖动把手：在组头上按下并移动超过阈值即激活，
//! 拖动期间列表照常显示，只在落点画一条亮横线。落点只能是**组边界**——按
//! 指针越过几个整组块的中点换算「插到第几个同层组之前」，指到组内任务中间
//! 也一样，永远不会落进组内。本地组只在本地段内换位，SSH 子组只在自己
//! 主机内换位。
//!
//! 落点所在区由线正下方那个组决定（没有则看最后一个组）：下方是置顶组 →
//! 落进置顶区（已置顶的保持、未置顶的变置顶）；否则落在未置顶区（已置顶的
//! 取消置顶）。松手才提交（[`GroupOrder::drop_group`]）；未过阈值的点击仍是
//! 折叠。指针捕获沿用标签拖拽的全窗罩层与根节点续接（插入点在 `render.rs`）；
//! 松开事件丢失时，下一次无按键移动即取消、不提交。
//!
//! 列表溢出时拖动不自动滚动：够不到的组先滚进来再拖。

use gpui::{App, Context, Pixels, Point, SharedString};

use super::*;

/// 落点：插到第几个同层组之前、所在区、指示线位置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::gpui_shell::workspace) struct GroupDrop {
    /// 插到第几个同层组之前（按显示顺序计，不含被拖的组；等于同层组数即
    /// 排到最后）。
    pub(in crate::gpui_shell::workspace) insert_at: usize,
    /// 落点在置顶区。
    pub(in crate::gpui_shell::workspace) into_pinned: bool,
    /// 指示线的 y（列表内容坐标：相对列表顶，已含滚动偏移）。
    pub(in crate::gpui_shell::workspace) line_content_y: f32,
}

/// 进行中的整组拖动：按下即登记，未过阈值前与普通点击无异；激活后由全窗
/// 罩层 / 根节点续接喂指针位置，松手才提交。
#[derive(Clone, Debug, PartialEq)]
pub(in crate::gpui_shell::workspace) struct GroupDrag {
    pub(in crate::gpui_shell::workspace) scope: SharedString,
    pub(in crate::gpui_shell::workspace) key: SharedString,
    press_x: f32,
    press_y: f32,
    pub(in crate::gpui_shell::workspace) active: bool,
    pub(in crate::gpui_shell::workspace) drop: Option<GroupDrop>,
}

/// 一个组在列表里占据的块（内容坐标）：组头顶边到组内末行底边。只有
/// 「项目/分支」组头（本地组与 SSH 子组）成块；主机头只用来切换容器。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GroupBlock {
    pub(super) scope: SharedString,
    pub(super) key: SharedString,
    pub(super) pinned: bool,
    pub(super) top: f32,
    pub(super) bottom: f32,
}

struct OpenBlock {
    key: SharedString,
    pinned: bool,
    top: f32,
}

fn close_block(
    blocks: &mut Vec<GroupBlock>,
    open: &mut Option<OpenBlock>,
    scope: &SharedString,
    bottom: f32,
) {
    if let Some(open) = open.take() {
        blocks.push(GroupBlock {
            scope: scope.clone(),
            key: open.key,
            pinned: open.pinned,
            top: open.top,
            bottom,
        });
    }
}

/// 从行模型与高度表推出全部组块。主机头之后的组头归该主机；分区头、
/// 最近任务的行都会结束当前块。
pub(super) fn group_blocks(rows: &[SidebarRow], heights: &[f32], gap: f32) -> Vec<GroupBlock> {
    let mut blocks = Vec::new();
    let mut scope = SharedString::from(LOCAL_GROUP_SCOPE);
    let mut open: Option<OpenBlock> = None;
    let mut last_bottom = 0.0;
    for (ix, row) in rows.iter().enumerate() {
        let top = last_bottom + if ix == 0 { 0.0 } else { gap };
        let bottom = top + heights[ix];
        match row {
            SidebarRow::HostHeader { key, .. } => {
                close_block(&mut blocks, &mut open, &scope, last_bottom);
                scope = key.clone();
            },
            SidebarRow::GroupHeader { key, pinned, .. } => {
                close_block(&mut blocks, &mut open, &scope, last_bottom);
                open = Some(OpenBlock { key: key.clone(), pinned: *pinned, top });
            },
            SidebarRow::Tab { ix: _ } => {},
            _ => close_block(&mut blocks, &mut open, &scope, last_bottom),
        }
        last_bottom = bottom;
    }
    close_block(&mut blocks, &mut open, &scope, last_bottom);
    blocks
}

/// 落点换算（`pointer_y` 为列表内容坐标）。同层其他组（不含被拖的组）各取
/// 块中点，指针越过几个中点就插到第几个组之后，越界夹到首尾；指示线画在
/// 落点后方那一组的上沿之前（排到最后则画在末组下沿之后）。没有同层其他
/// 组就没有落点。
pub(super) fn group_drop(
    blocks: &[GroupBlock],
    scope: &SharedString,
    key: &SharedString,
    pointer_y: f32,
    gap: f32,
) -> Option<GroupDrop> {
    let others: Vec<&GroupBlock> =
        blocks.iter().filter(|block| block.scope == *scope && block.key != *key).collect();
    let (first, last) = (others.first()?, others.last()?);
    let y = pointer_y.clamp(first.top, last.bottom);
    let mut insert_at = 0;
    for (ix, block) in others.iter().enumerate() {
        if (block.top + block.bottom) * 0.5 <= y {
            insert_at = ix + 1;
        }
    }
    let below = others.get(insert_at).unwrap_or(last);
    let line_content_y = match others.get(insert_at) {
        Some(next) => next.top - gap * 0.5,
        None => last.bottom + gap * 0.5,
    };
    Some(GroupDrop { insert_at, into_pinned: below.pinned, line_content_y })
}

/// 某组键所在的顺序容器：本地段，或它最近的上级主机头（行模型里组键唯一）。
pub(in crate::gpui_shell::workspace) fn group_scope(
    workspace: &NebulaWorkspace,
    key: &SharedString,
    cx: &App,
) -> SharedString {
    let mut scope = SharedString::from(LOCAL_GROUP_SCOPE);
    for row in workspace.sidebar_list_rows(cx) {
        match row {
            SidebarRow::HostHeader { key: host, .. } => scope = host,
            SidebarRow::GroupHeader { key: group, .. } if group == *key => return scope,
            _ => {},
        }
    }
    scope
}

impl NebulaWorkspace {
    /// 组头按下：登记待命拖动。未过移动阈值前与普通点击完全一样（折叠仍由
    /// click 合成负责）。
    pub(in crate::gpui_shell::workspace) fn begin_group_drag(
        &mut self,
        key: SharedString,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.sidebar_groups.group_drag = Some(GroupDrag {
            scope: group_scope(self, &key, cx),
            key,
            press_x: f32::from(position.x),
            press_y: f32::from(position.y),
            active: false,
            drop: None,
        });
    }

    /// 根节点续接：指针移出侧栏后侧栏根收不到 move，待命拖动由这里接着喂。
    pub(in crate::gpui_shell::workspace) fn continue_pending_group_drag(
        &mut self,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.sidebar_groups.group_drag.as_ref().is_some_and(|drag| !drag.active) {
            self.update_group_drag(position, true, cx);
        }
    }

    /// 喂一次指针位置：过阈值即激活；激活后换算落点。`pressed` 为假（松开
    /// 事件丢了：罩层没来得及渲染、或窗外松手）即取消，不提交。
    pub(in crate::gpui_shell::workspace) fn update_group_drag(
        &mut self,
        position: Point<Pixels>,
        pressed: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((scope, key, was_active)) = self
            .sidebar_groups
            .group_drag
            .as_ref()
            .map(|drag| (drag.scope.clone(), drag.key.clone(), drag.active))
        else {
            return;
        };
        if !pressed {
            self.sidebar_groups.group_drag = None;
            if was_active {
                cx.notify();
            }
            return;
        }
        let (x, y) = (f32::from(position.x), f32::from(position.y));
        {
            let drag = self.sidebar_groups.group_drag.as_mut().expect("checked above");
            if !drag.active {
                if (y - drag.press_y).abs() < TAB_DRAG_THRESHOLD
                    && (x - drag.press_x).abs() < TAB_DRAG_THRESHOLD
                {
                    return;
                }
                drag.active = true;
            }
        }
        let drop = self.group_drop_at(scope, key, y, cx);
        let drag = self.sidebar_groups.group_drag.as_mut().expect("checked above");
        if drag.drop != drop {
            drag.drop = drop;
        }
        cx.notify();
    }

    /// 松手：激活且算出落点才提交顺序；返回是否结算了一次激活的拖动（调用方
    /// 据此吞掉这次释放，免得落到下层元素）。
    pub(in crate::gpui_shell::workspace) fn release_group_drag(
        &mut self,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(drag) = self.sidebar_groups.group_drag.take() else {
            return false;
        };
        if !drag.active {
            return false;
        }
        if let Some(drop) = drag.drop {
            let displayed = self.displayed_group_keys(&drag.scope, &drag.key, cx);
            self.sidebar_groups.order.drop_group(
                &drag.scope,
                &drag.key,
                &displayed,
                drop.insert_at,
                drop.into_pinned,
            );
        }
        cx.notify();
        true
    }

    /// 当前落点（事件路径现算，纯内存）。
    fn group_drop_at(
        &self,
        scope: SharedString,
        key: SharedString,
        pointer_y: f32,
        cx: &App,
    ) -> Option<GroupDrop> {
        if self.tabs_viewport_h < 1.0 {
            return None;
        }
        let rows = self.sidebar_list_rows(cx);
        let (heights, offsets) = self.rows_geometry(&rows, cx);
        let window = self.rows_window(&rows, &heights);
        let gap = tab_scroll::tab_row_gap(self.density);
        let blocks = group_blocks(&rows, &heights, gap);
        let content_y = pointer_y - f32::from(self.tabs_list_origin.y)
            + offsets.get(window.scroll).copied().unwrap_or(0.0);
        group_drop(&blocks, &scope, &key, content_y, gap)
    }

    /// 某容器里除被拖的组以外现有的组键，按显示顺序（置顶组在前）——提交
    /// 落点时的下标口径。
    fn displayed_group_keys(
        &self,
        scope: &SharedString,
        dragged: &SharedString,
        cx: &App,
    ) -> Vec<SharedString> {
        let rows = self.sidebar_list_rows(cx);
        let metrics = self.row_metrics(cx);
        let heights: Vec<f32> = rows.iter().map(|row| row_height(row, &metrics)).collect();
        group_blocks(&rows, &heights, 0.0)
            .into_iter()
            .filter(|block| block.scope == *scope && block.key != *dragged)
            .map(|block| block.key)
            .collect()
    }
}

#[cfg(test)]
mod tests;
