//! 通知点击聚焦的回归：通知是显式请求看到任务，分组侧栏据此展开被用户
//! 折叠的分组链（用户 2026-12-09 裁定）。入口依赖窗口注册表，所以经真实
//! 开窗路径（`transfer_tests::open_test_window`）。

use super::*;
use crate::gpui_shell::workspace::task_groups::SidebarRow;
use gpui::TestAppContext;

/// 当前任务所在组被用户折叠后点它的通知：当前标签没变，`activate_tab` 不
/// 触发揭示，入口自己再展开一次。
#[gpui::test]
fn a_notification_for_the_current_task_expands_its_collapsed_group(cx: &mut TestAppContext) {
    super::transfer_tests::initialize_test(cx);
    let (workspace, pane, key) = cx.update(|cx| {
        let (_id, workspace) = super::transfer_tests::open_test_window(cx, 1);
        // 分组侧栏：揭示走分组分支，展开才生效。真实开窗的首帧会按持久化
        // 设置重装全局，所以在开窗之后装。
        let mut settings = crate::gpui_shell::config::Settings::factory_baseline_settings();
        settings.ai_agent_sidebar = true;
        cx.set_global(settings);
        let (pane, key) = {
            let workspace = workspace.read(cx);
            let pane = match &workspace.tabs[0] {
                WorkspaceTab::Terminal { focused, .. } => *focused,
                _ => unreachable!("a terminal tab"),
            };
            (pane, workspace.tab_group_info(0, cx).key.clone())
        };
        (workspace, pane, key)
    });
    cx.update(|cx| {
        workspace.update(cx, |workspace, cx| workspace.toggle_sidebar_group(key, cx));
    });
    cx.run_until_parked();
    cx.update(|cx| {
        let has_task_row = |workspace: &NebulaWorkspace, cx: &App| {
            workspace
                .sidebar_list_rows(cx)
                .iter()
                .any(|row| matches!(row, SidebarRow::Tab { ix: 0 }))
        };
        assert!(
            !has_task_row(workspace.read(cx), cx),
            "the collapsed group hides the current task"
        );
        focus_notification(Some(pane), cx);
        let workspace = workspace.read(cx);
        assert!(
            workspace.sidebar_groups.collapsed.values().all(|collapsed| !*collapsed),
            "a notification for the current task expands its group"
        );
        assert!(has_task_row(workspace, cx), "the current task has its row back");
    });
}
