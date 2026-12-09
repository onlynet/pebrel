//! 关闭当前标签后的落点（用户 2026-12-09 裁定；fork 独占）。
//!
//! 上游 `finish_close_tab` 保下标：关掉当前标签后，排在它后面的标签补位被
//! 激活（关的是最后一个才落到前一个）。设置 `tab_close_recent` 打开后改选
//! **上次访问的另一个标签**。访问次序不另起炉灶，直接读上游的
//! [`TabMeta::sidebar_selected`]——激活路径上的 `reveal_active_tab` 每次换到
//! 新标签时打的「最近选中时间」（上游经典侧栏「最近选中」排序用的同一字段）。
//!
//! 只接管「关掉的是当前标签」这一种情况：关后台标签时当前标签不动（上游
//! 行为）。记录只在内存里：重启后只有恢复出来的当前标签带时间戳，此时第一
//! 次关闭回落到上游下标规则；落点是休眠标签时沿用上游的休眠占位，不自动
//! 唤醒。

use super::*;

/// 最近选中的标签下标：`sidebar_selected` 最大者。都没有记录（刚启动，或
/// 剩下的都是从没激活过的后台标签）时返回 `None`，调用方保持上游落点。
fn most_recently_selected(metas: &[TabMeta]) -> Option<usize> {
    metas
        .iter()
        .enumerate()
        .filter_map(|(ix, meta)| meta.sidebar_selected.map(|at| (ix, at)))
        .max_by_key(|(_, at)| *at)
        .map(|(ix, _)| ix)
}

impl NebulaWorkspace {
    /// 关掉的是当前标签、且设置开启时，把 `active` 改成剩余标签里上次访问
    /// 的那个。调用点在 `remove_tab_at` 与上游下标修正**之后**：被关标签的
    /// 元数据已出列，剩余标签里时间戳最新的即落点，下标已是关闭后的口径。
    pub(super) fn activate_recent_tab_after_close(&mut self, closed_active: bool, cx: &gpui::App) {
        if !closed_active || !crate::gpui_shell::config::tab_close_recent(cx) {
            return;
        }
        if let Some(target) = most_recently_selected(&self.tab_meta) {
            self.active = target;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    fn stamped(seconds_ago: u64) -> TabMeta {
        TabMeta {
            sidebar_selected: Some(Instant::now() - Duration::from_secs(seconds_ago)),
            ..TabMeta::default()
        }
    }

    #[test]
    fn picks_the_latest_selection_whatever_its_index() {
        let metas = [stamped(3), stamped(1), stamped(2)];
        assert_eq!(most_recently_selected(&metas), Some(1));
        let metas = [stamped(1), stamped(3), stamped(2)];
        assert_eq!(most_recently_selected(&metas), Some(0));
    }

    #[test]
    fn never_selected_tabs_do_not_count_and_no_history_means_none() {
        let metas = [TabMeta::default(), stamped(5), TabMeta::default()];
        assert_eq!(most_recently_selected(&metas), Some(1));
        assert_eq!(most_recently_selected(&[TabMeta::default(), TabMeta::default()]), None);
        assert_eq!(most_recently_selected(&[]), None);
    }
}
