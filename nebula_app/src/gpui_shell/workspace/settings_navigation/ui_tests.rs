use super::super::*;
use gpui::{Modifiers, TestAppContext, VisualTestContext};

/// 测试基准设置：共享实现见 [`crate::gpui_shell::config::Settings::
/// factory_baseline_settings`]（钉出厂默认，隔离本机持久化）。
fn baseline_settings() -> crate::gpui_shell::config::Settings {
    crate::gpui_shell::config::Settings::factory_baseline_settings()
}

fn open_workspace(
    count: usize,
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<NebulaWorkspace>, VisualTestContext) {
    let directory = tempfile::tempdir().unwrap();
    let hub = crate::runtime_api::RuntimeHub::new();
    cx.update(|cx| {
        gpui_component::init(cx);
        // init 内部会从真实 RuntimeSettings 重新 set_global，测试基准必须
        // 装在它之后才能生效（否则被本机持久化设置覆盖）。
        crate::gpui_shell::math_view::register(cx);
        crate::gpui_shell::file_editor::init(cx);
        init(cx);
        cx.set_global(baseline_settings());
        windowing::initialize(cx, hub.clone());
    });
    let mut workspace_out = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            NebulaWorkspace::new(
                window,
                None,
                None,
                1,
                hub,
                windowing::WorkspaceStartup::Empty,
                windowing::WindowRole::Regular,
                cx,
            )
        });
        workspace.update(cx, |workspace, cx| {
            workspace.tabs_position = nebula_settings::TabsPositionName::Top;
            for index in 0..count {
                let path = directory.path().join(format!("tab-{index}.txt"));
                // 行尾跟随平台：Windows 上编辑器把 LF 规范化为 CRLF，文档会
                // 立刻被判 dirty，关闭 Code tab 时弹确认框拦截——fixture 写
                // 平台原生行尾才能保持「打开即干净」的前置。
                std::fs::write(
                    &path,
                    if std::env::consts::OS == "windows" { "fixture\r\n" } else { "fixture\n" },
                )
                .unwrap();
                let view =
                    cx.new(|cx| crate::gpui_shell::code_tab::CodeTabView::new(path, window, cx));
                let subscription = cx.subscribe(&view, |_, _, _, _| {});
                workspace.insert_tab_at(
                    workspace.tabs.len(),
                    WorkspaceTab::Code { view, _subscription: subscription },
                    TabMeta::default(),
                );
            }
            workspace.open_settings(window, cx);
        });
        workspace_out = Some(workspace.clone());
        Root::new(workspace, window, cx)
    });
    window.run_until_parked();
    window.simulate_resize(gpui::size(px(1280.0), px(900.0)));
    workspace_out.as_ref().unwrap().update(window, |workspace, cx| {
        workspace.tabs_position = nebula_settings::TabsPositionName::Top;
        workspace.sync_settings_layout(false);
        cx.notify();
    });
    window.run_until_parked();
    // 窗口首帧的外观回调（observe_window_appearance → apply_runtime_
    // settings）会从真实持久化重装 `Settings` global，把此前装的测试基准
    // 覆盖掉；窗口就绪后在最终帧前重装一次基准。
    window.update(|_, cx| cx.set_global(baseline_settings()));
    (directory, workspace_out.unwrap(), window.clone())
}

fn click_tab(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = tab_bounds(selector, cx);
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
}

fn tab_bounds(selector: &'static str, cx: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    redraw(cx);
    cx.debug_bounds(selector).unwrap_or_else(|| panic!("visible tab bounds for {selector}"))
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// 分组侧栏（任务分组/最近任务）测试的前置：打开「AI Agent 侧边栏」开关
/// 并重画。全局 `Settings` 重建即热切换，无需重开窗口。
fn enable_agent_sidebar(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let mut settings = baseline_settings();
        settings.ai_agent_sidebar = true;
        cx.set_global(settings);
    });
    cx.run_until_parked();
}

fn numbered_tab_shortcuts() -> [&'static str; 2] {
    if crate::platform::Platform::current() == crate::platform::Platform::MacOS {
        ["cmd-1", "cmd-3"]
    } else {
        ["ctrl-1", "ctrl-3"]
    }
}

#[gpui::test]
fn settings_sidebar_is_flush_with_the_titlebar_and_gear_closes_the_page(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(1, cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = nebula_settings::TabsPositionName::Sidebar;
        workspace.sync_settings_layout(true);
        cx.notify();
    });
    for width in [1280.0, 760.0] {
        cx.simulate_resize(gpui::size(px(width), px(768.0)));
        let title = tab_bounds("settings-sidebar-titlebar", &mut cx);
        let sidebar = cx.debug_bounds("settings-sidebar").unwrap();
        let content = cx.debug_bounds("settings-content").unwrap();
        assert_eq!(sidebar.left(), title.left());
        assert_eq!(sidebar.top(), title.bottom());
        assert_eq!(sidebar.right(), title.right());
        assert_eq!(sidebar.bottom(), content.bottom());
        if let Some(divider) = cx.debug_bounds("settings-sidebar-divider") {
            assert_eq!(divider.top(), title.top());
            assert_eq!(divider.right(), content.left());
            assert_eq!(divider.bottom(), content.bottom());
            assert_eq!(divider.size.width, px(1.0));
        } else {
            let divider = cx.debug_bounds("settings-nav-divider").unwrap();
            let title_divider = cx.debug_bounds("settings-titlebar-divider").unwrap();
            assert_eq!(title_divider.left(), divider.left());
            assert_eq!(title_divider.right(), divider.right());
            assert_eq!(sidebar.right(), divider.left());
            assert_eq!(divider.right(), content.left());
        }
    }
    let gear = tab_bounds("open-settings", &mut cx);
    cx.simulate_click(gpui::point(gear.right() - px(2.0), gear.center().y), Modifiers::default());
    assert!(!workspace.read_with(&cx, |workspace, _| workspace.settings_open));
    click_tab("open-settings", &mut cx);
    assert!(workspace.read_with(&cx, |workspace, _| workspace.settings_open));
}

#[gpui::test]
fn clicking_settings_parent_collapses_and_reopens_its_children(cx: &mut TestAppContext) {
    let (_directory, _, mut cx) = open_workspace(1, cx);
    click_tab("settings-nav-1", &mut cx);
    let child = "settings-nav-child-1-0";
    if cx.debug_bounds(child).is_none() {
        click_tab("settings-nav-1", &mut cx);
    }
    assert!(cx.debug_bounds(child).is_some());
    click_tab("settings-nav-1", &mut cx);
    assert!(cx.debug_bounds(child).is_none());
    click_tab("settings-nav-1", &mut cx);
    assert!(cx.debug_bounds(child).is_some());
}

#[gpui::test]
fn switching_top_tabs_keeps_settings_reachable_until_explicit_close(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(2, cx);
    let settings_id = workspace.read_with(&cx, |workspace, _| {
        assert_eq!(workspace.tabs_position, nebula_settings::TabsPositionName::Top);
        assert_eq!(workspace.top_tab_count(), 3);
        workspace.settings_surface.as_ref().unwrap().0.entity_id()
    });
    if cx.update(|window, _| {
        crate::platform::window_chrome::layout(window)
            .is_some_and(|layout| layout.native_controls_visible)
    }) {
        let settings = tab_bounds("top-tab-2", &mut cx);
        let title = tab_bounds("workspace-titlebar", &mut cx);
        assert!((settings.center().y - title.center().y).abs() <= px(0.5));
    }
    for (index, selector) in [(0, "top-tab-0"), (1, "top-tab-1"), (0, "top-tab-0")] {
        click_tab(selector, &mut cx);
        workspace.read_with(&cx, |workspace, _| {
            assert!(!workspace.settings_open);
            assert_eq!(workspace.active, index);
            assert_eq!(workspace.top_tab_count(), 3, "switching must retain the settings tab");
        });
        click_tab("top-tab-2", &mut cx);
        workspace.read_with(&cx, |workspace, _| {
            assert!(workspace.settings_open);
            assert_eq!(workspace.top_tab_count(), 3);
            assert_eq!(workspace.settings_surface.as_ref().unwrap().0.entity_id(), settings_id);
        });
    }
    click_tab("top-tab-0", &mut cx);
    let bounds = tab_bounds("top-tab-2", &mut cx);
    cx.simulate_mouse_down(bounds.center(), gpui::MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(bounds.center(), gpui::MouseButton::Middle, Modifiers::default());
    cx.run_until_parked();
    workspace.read_with(&cx, |workspace, _| {
        assert!(!workspace.settings_open);
        assert_eq!(workspace.active, 0);
        assert_eq!(workspace.top_tab_count(), 2);
    });
}

#[gpui::test]
fn keyboard_navigation_can_return_to_background_settings(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(2, cx);
    let [first_tab, third_tab] = numbered_tab_shortcuts();
    for shortcut in [first_tab, "alt-1"] {
        cx.simulate_keystrokes(shortcut);
        assert!(!workspace.read_with(&cx, |workspace, _| workspace.settings_open));
        cx.simulate_keystrokes(third_tab);
        assert!(workspace.read_with(&cx, |workspace, _| workspace.settings_open));
        cx.simulate_keystrokes("ctrl-tab");
        assert!(!workspace.read_with(&cx, |workspace, _| workspace.settings_open));
        cx.simulate_keystrokes("ctrl-shift-tab");
        assert!(workspace.read_with(&cx, |workspace, _| workspace.settings_open));
    }
    cx.simulate_keystrokes("ctrl-shift-w");
    assert_eq!(workspace.read_with(&cx, |workspace, _| workspace.top_tab_count()), 2);
    cx.simulate_keystrokes(third_tab);
    assert!(!workspace.read_with(&cx, |workspace, _| workspace.settings_open));
}

#[gpui::test]
fn settings_survives_overflow_and_layout_changes(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(12, cx);
    cx.simulate_resize(gpui::size(px(760.0), px(900.0)));
    cx.simulate_keystrokes(numbered_tab_shortcuts()[0]);
    for position in
        [nebula_settings::TabsPositionName::Sidebar, nebula_settings::TabsPositionName::Top]
    {
        workspace.update(&mut cx, |workspace, cx| {
            workspace.tabs_position = position;
            workspace.sync_settings_layout(false);
            cx.notify();
        });
        assert_eq!(workspace.read_with(&cx, |workspace, _| workspace.top_tab_count()), 13);
    }
    cx.simulate_keystrokes("ctrl-shift-tab");
    let settings = tab_bounds("top-tab-12", &mut cx);
    assert!(settings.origin.x >= px(0.0) && settings.right() <= px(760.0));
    workspace.read_with(&cx, |workspace, _| assert!(workspace.settings_open));
}

#[gpui::test]
fn instant_slide_animation_keeps_the_side_panel_static(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(1, cx);
    // With the slide animation off, folding the main sidebar for the settings
    // page must not arm the fold animation: the column snaps into place.
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = nebula_settings::TabsPositionName::Sidebar;
        workspace.settings_open = true;
        workspace.sidebar_collapsed = false;
        workspace.sync_settings_layout(true);
    });
    workspace.read_with(&cx, |workspace, _| {
        assert!(workspace.sidebar_collapsed, "sidebar mode folds for settings");
        assert!(!workspace.sidebar_fold_armed, "instant: fold animation not armed");
    });
    // The default slide mode keeps arming the fold as before.
    workspace.update(&mut cx, |workspace, _| {
        workspace.sidebar_collapsed = false;
        workspace.sync_settings_layout(false);
    });
    workspace.read_with(&cx, |workspace, _| {
        assert!(workspace.sidebar_fold_armed, "slide: fold animation armed");
    });
    workspace.update(&mut cx, |workspace, _| workspace.sync_settings_layout(true));
    workspace.read_with(&cx, |workspace, _| {
        assert!(workspace.sidebar_collapsed);
        assert!(!workspace.sidebar_fold_armed, "mode switch must clear an unchanged fold");
    });
}

#[gpui::test]
fn closing_last_regular_tab_keeps_settings_until_it_is_closed(cx: &mut TestAppContext) {
    // Windows test host: ctrl-shift-w does not reach workspace actions; Linux
    // CI owns this regression（运行时跳过不占 platform cfg 预算）。
    if std::env::consts::OS == "windows" {
        return;
    }
    let (_directory, workspace, mut cx) = open_workspace(1, cx);
    click_tab("top-tab-0", &mut cx);
    cx.simulate_keystrokes("ctrl-shift-w");
    workspace.read_with(&cx, |workspace, _| {
        assert!(workspace.tabs.is_empty());
        assert!(workspace.settings_open);
        assert_eq!(workspace.top_tab_count(), 1);
    });
    cx.simulate_keystrokes("ctrl-shift-w");
    assert!(cx.read(|cx| cx.windows().is_empty()));
}

#[gpui::test]
fn density_changes_real_tab_bounds_and_sidebar_drag_pitch(cx: &mut TestAppContext) {
    use nebula_settings::{DensityName, TabsPositionName};

    let (_directory, workspace, mut cx) = open_workspace(8, cx);
    enable_agent_sidebar(&mut cx);
    click_tab("top-tab-0", &mut cx);
    for position in [TabsPositionName::Sidebar, TabsPositionName::Top] {
        // 侧栏条目是第一行 + 最多两行摘要，行高比顶栏 tab 高一档；这里全是
        // 非终端 tab，同归「工作区」兜底组，相邻条目按统一节距排布。行高
        // 从同一派生函数取值（测试环境界面字号即默认 15px），避免两处硬编码。
        let std_entry = task_groups::sidebar_entry_height(&task_groups::RowMetrics::new(
            DensityName::Standard,
            15.0,
        ));
        let compact_entry = task_groups::sidebar_entry_height(&task_groups::RowMetrics::new(
            DensityName::Compact,
            15.0,
        ));
        for (density, height, gap, sidebar_entry_height, title_height) in [
            (DensityName::Standard, 34.0, 8.0, std_entry, 48.0),
            (DensityName::Compact, 32.0, 4.0, compact_entry, 48.0),
            (DensityName::Standard, 34.0, 8.0, std_entry, 48.0),
        ] {
            workspace.update(&mut cx, |workspace, cx| {
                workspace.tabs_position = position;
                workspace.density = density;
                workspace.sync_settings_layout(tab_reveal_instant(cx));
                workspace.reveal_active_tab(cx);
                cx.notify();
            });
            cx.run_until_parked();
            let sidebar = position == TabsPositionName::Sidebar;
            let first = tab_bounds(if sidebar { "sidebar-tab-0" } else { "top-tab-0" }, &mut cx);
            let second = tab_bounds(if sidebar { "sidebar-tab-1" } else { "top-tab-1" }, &mut cx);
            let native = cx.update(|window, _| crate::platform::window_chrome::layout(window));
            let title = tab_bounds("workspace-titlebar", &mut cx);
            let expected_height = if sidebar { sidebar_entry_height } else { height };
            if !sidebar && native.is_some_and(|layout| layout.native_controls_visible) {
                // A one-pixel bottom border can shift the content center by half a pixel.
                for tab in [first, second] {
                    assert!((tab.center().y - title.center().y).abs() <= px(0.5));
                    assert!((tab.bottom() - title.bottom()).abs() <= px(1.0));
                }
            } else {
                assert_eq!(f32::from(first.size.height), expected_height);
                assert_eq!(f32::from(second.size.height), expected_height);
            }
            if sidebar {
                assert_eq!(f32::from(second.top() - first.top()), expected_height + gap);
            }
            assert_eq!(
                f32::from(title.size.height),
                native.map_or(title_height, |layout| layout.height)
            );

            // Padding belongs to the tab's actual click target in either density.
            let point = gpui::point(second.left() + px(8.0), second.bottom() - px(2.0));
            cx.simulate_click(point, Modifiers::default());
            workspace.read_with(&cx, |workspace, _| assert_eq!(workspace.active, 1));
            if sidebar {
                // 分组视图不做组内拖拽重排（组由 cwd 派生），但保留按下待命
                // 装填（click 合成链路依赖）；按下后不得激活拖拽。
                cx.simulate_mouse_down(point, gpui::MouseButton::Left, Modifiers::default());
                workspace.read_with(&cx, |workspace, _| {
                    assert!(workspace.tab_drag.as_ref().is_none_or(|drag| !drag.active));
                });
                cx.simulate_mouse_up(point, gpui::MouseButton::Left, Modifiers::default());
            }
        }
    }
}

#[gpui::test]
fn recent_sessions_partition_groups_history_by_project(cx: &mut TestAppContext) {
    use nebula_settings::TabsPositionName;

    let (_directory, workspace, mut cx) = open_workspace(2, cx);
    enable_agent_sidebar(&mut cx);
    click_tab("top-tab-0", &mut cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = TabsPositionName::Sidebar;
        workspace.sync_settings_layout(false);
        // 注入三段历史：alpha 项目两条（最新在前）+ beta 项目一条；数据新鲜，
        // 门控轮询不会在测试里触发真实磁盘扫描。
        let now = std::time::SystemTime::now();
        let ago = |mins: u64| now - std::time::Duration::from_secs(mins * 60);
        workspace.recent_sessions.install_test_sessions(vec![
            crate::ai_sessions::AiSession::test_session_at(
                crate::ai_sessions::AiSessionSource::Claude,
                "s-alpha-1",
                "任务一",
                "D--repo-alpha",
                ago(1),
            ),
            crate::ai_sessions::AiSession::test_session_at(
                crate::ai_sessions::AiSessionSource::Codex,
                "s-beta",
                "任务三",
                r"D:\beta",
                ago(5),
            ),
            crate::ai_sessions::AiSession::test_session_at(
                crate::ai_sessions::AiSessionSource::Claude,
                "s-alpha-2",
                "任务二",
                "D--repo-alpha",
                ago(10),
            ),
        ]);
        // 启动默认收起（分区头钉底），先展开再验证内容排布。
        workspace.toggle_recent_sessions(cx);
        cx.notify();
    });
    cx.run_until_parked();
    // 分区头 + 项目组头 + 条目按序排在统一列表内（TABS 段下方）。
    let header = tab_bounds("sidebar-recent-toggle", &mut cx);
    let group_alpha = tab_bounds("recent-group-D--repo-alpha", &mut cx);
    let alpha1 = tab_bounds("recent-session-s-alpha-1", &mut cx);
    let alpha2 = tab_bounds("recent-session-s-alpha-2", &mut cx);
    let beta = tab_bounds("recent-session-s-beta", &mut cx);
    assert!(header.bottom() <= group_alpha.origin.y, "recent header sits above its groups");
    assert!(group_alpha.bottom() <= alpha1.origin.y, "group header sits above its entries");
    // 条目与 TABS 同解剖（第一行 + 两行标题带），行高同源。
    let entry_h = task_groups::sidebar_entry_height(&task_groups::RowMetrics::new(
        nebula_settings::DensityName::Standard,
        15.0,
    ));
    assert_eq!(f32::from(alpha1.size.height), entry_h, "recent rows share the entry height");
    assert!(alpha1.bottom() <= alpha2.origin.y, "newer session renders above the older one");
    assert!(alpha2.bottom() <= beta.origin.y, "the second project follows the first");
    // 折叠单个项目组：条目消失、组头保留（同 TABS 组折叠语义）。
    workspace.update(&mut cx, |workspace, cx| {
        workspace.toggle_sidebar_group("recent:D--repo-alpha".into(), cx);
    });
    cx.run_until_parked();
    tab_bounds("recent-group-D--repo-alpha", &mut cx);
    assert!(
        cx.debug_bounds("recent-session-s-alpha-1").is_none(),
        "collapsed recent group hides its entries"
    );
    assert!(cx.debug_bounds("recent-session-s-beta").is_some(), "other groups stay visible");
    workspace.update(&mut cx, |workspace, cx| {
        workspace.toggle_sidebar_group("recent:D--repo-alpha".into(), cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("recent-session-s-alpha-1").is_some(), "expanding brings entries back");
    // 收起分区：组头与条目一起消失；分区头钉在滚动区底部（列表外），
    // 位于最后一个 tab 条目之下。
    workspace.update(&mut cx, |workspace, cx| {
        workspace.toggle_recent_sessions(cx);
    });
    cx.run_until_parked();
    let pinned = tab_bounds("sidebar-recent-toggle", &mut cx);
    // 设置 tab 是虚拟 tab（不进 self.tabs），本测试只有两个真实条目。
    let last_tab = tab_bounds("sidebar-tab-1", &mut cx);
    assert!(
        pinned.origin.y >= last_tab.bottom() - px(1.0),
        "collapsed recent header pins to the sidebar bottom"
    );
    assert!(
        cx.debug_bounds("recent-group-D--repo-alpha").is_none(),
        "collapsed partition hides groups"
    );
    assert!(
        cx.debug_bounds("recent-session-s-alpha-1").is_none(),
        "collapsed partition hides entries"
    );
}

#[gpui::test]
fn sidebar_scrolls_as_one_list_when_content_overflows(cx: &mut TestAppContext) {
    use nebula_settings::TabsPositionName;

    let (_directory, workspace, mut cx) = open_workspace(2, cx);
    enable_agent_sidebar(&mut cx);
    click_tab("top-tab-0", &mut cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = TabsPositionName::Sidebar;
        workspace.sync_settings_layout(false);
        // 两个项目 × 10 条：与 TABS 段合计远超一屏，统一列表必须整体可滚。
        let now = std::time::SystemTime::now();
        let ago = |mins: u64| now - std::time::Duration::from_secs(mins * 60);
        let mut sessions = Vec::new();
        for (project, prefix) in [("D--big-alpha", "s-a-"), (r"D:\big-beta", "s-b-")] {
            for index in 0..10 {
                sessions.push(crate::ai_sessions::AiSession::test_session_at(
                    crate::ai_sessions::AiSessionSource::Claude,
                    &format!("{prefix}{index}"),
                    "任务",
                    project,
                    ago(index as u64 + 1),
                ));
            }
        }
        workspace.recent_sessions.install_test_sessions(sessions);
        // 启动默认收起，展开后内容才足以溢出一屏。
        workspace.toggle_recent_sessions(cx);
        cx.notify();
    });
    cx.run_until_parked();

    // 初态：「当前任务」分区头钉在列表上方，末尾条目在折叠线以下。
    redraw(&mut cx);
    let pinned = tab_bounds("sidebar-tabs-toggle", &mut cx);
    assert!(cx.debug_bounds("recent-session-s-b-9").is_none(), "last entry starts below the fold");

    // 悬停 thumb 的绘制属于 paint 期 hover 求值，测试环境对该链路不稳定
    // （同组头 on_click 的已知问题），这里只锁定滚动几何本身。滚轮派发
    // 依赖 mouse_hit_test：先绘一帧注册 hitbox，再把指针移到列表上。
    let anchor = tab_bounds("sidebar-tab-0", &mut cx).center();
    cx.simulate_mouse_move(anchor, None, Modifiers::default());
    redraw(&mut cx);

    // 滚轮下滚：任务行从钉顶分区头下面滚出、末尾条目滚入——两个分区在同一
    // 个列表里；分区头自己留在原位（用户 2026-12-08 裁定：滚动后右侧 +/⋯
    // 仍可操作）。
    let wheel = |cx: &mut VisualTestContext, down: bool| {
        cx.simulate_event(gpui::ScrollWheelEvent {
            position: anchor,
            delta: gpui::ScrollDelta::Pixels(gpui::point(
                px(0.0),
                px(if down { -40.0 } else { 40.0 }),
            )),
            modifiers: Modifiers::default(),
            touch_phase: Default::default(),
        });
    };
    for _ in 0..20 {
        wheel(&mut cx, true);
        redraw(&mut cx);
    }
    let after = tab_bounds("sidebar-tabs-toggle", &mut cx);
    assert_eq!(after.origin, pinned.origin, "the tabs section header stays pinned");
    assert!(
        cx.debug_bounds("sidebar-tab-0").is_none(),
        "the task rows scroll out under the pinned header"
    );
    assert!(
        cx.debug_bounds("recent-session-s-b-9").is_some(),
        "the last entry scrolls into the window"
    );
    let list_top = workspace.read_with(&cx, |workspace, _| workspace.tabs_list_origin.y);
    assert!(
        after.bottom() <= list_top,
        "the pinned header sits above the scrolling list, never inside its clip"
    );

    // 滚回顶部：任务行回到分区头下面。
    for _ in 0..20 {
        wheel(&mut cx, false);
        redraw(&mut cx);
    }
    assert!(
        cx.debug_bounds("sidebar-tab-0").is_some(),
        "scrolling back brings the first task row back under the header"
    );

    // 收起最近任务分区后一屏可展示：即使指针仍在列表上，thumb 也不绘制
    // （不溢出时 overlay_scrollbar 返回 None）。
    workspace.update(&mut cx, |workspace, cx| {
        workspace.toggle_recent_sessions(cx);
    });
    cx.run_until_parked();
    redraw(&mut cx);
    cx.simulate_mouse_move(anchor, None, Modifiers::default());
    redraw(&mut cx);
    cx.run_until_parked();
    redraw(&mut cx);
    assert!(
        cx.debug_bounds("sidebar-list-thumb").is_none(),
        "no scrollbar when the list fits one screen"
    );
}

/// 任务超过一屏的 AI Agent 侧栏（20 个 tab，最近任务默认收起）。返回滚轮
/// 下滚 closure（指针已落在列表上）与列表视口底边读取器（探针写入的原点 +
/// 高度，即容器 overflow_hidden 的裁剪线）。
fn overflowing_agent_sidebar(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<NebulaWorkspace>,
    VisualTestContext,
    impl Fn(&mut VisualTestContext, usize),
    impl Fn(&mut VisualTestContext) -> gpui::Pixels,
) {
    use nebula_settings::TabsPositionName;

    let (directory, workspace, mut cx) = open_workspace(20, cx);
    enable_agent_sidebar(&mut cx);
    // 21 个顶栏 tab 超出 1280px，`top-tab-0` 会被裁掉点不到：直接走关闭设置
    // 的 API，侧栏折叠取即时布局（不走滑动动画）。
    workspace.update_in(&mut cx, |workspace, window, cx| {
        workspace.tabs_position = TabsPositionName::Sidebar;
        workspace.close_settings(window, cx);
        workspace.sync_settings_layout(true);
        cx.notify();
    });
    cx.run_until_parked();
    redraw(&mut cx);
    let probe = workspace.clone();
    let viewport_bottom = move |cx: &mut VisualTestContext| {
        probe.read_with(cx, |workspace, _| {
            workspace.tabs_list_origin.y + px(workspace.tabs_viewport_h)
        })
    };
    let anchor = tab_bounds("sidebar-tab-0", &mut cx).center();
    cx.simulate_mouse_move(anchor, None, Modifiers::default());
    redraw(&mut cx);
    let wheel_down = move |cx: &mut VisualTestContext, notches: usize| {
        for _ in 0..notches {
            cx.simulate_event(gpui::ScrollWheelEvent {
                position: anchor,
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-40.0))),
                modifiers: Modifiers::default(),
                touch_phase: Default::default(),
            });
            redraw(cx);
        }
    };
    (directory, workspace, cx, wheel_down, viewport_bottom)
}

#[gpui::test]
fn scrolling_to_the_bottom_shows_the_last_task_above_the_pinned_recent_header(
    cx: &mut TestAppContext,
) {
    // 「最近任务」折叠：分区头钉在列表下方，滚到底最后一个任务要完整露出
    // （2026-11-28 报：最后一行被列表底边裁掉，看起来像被分区头挡住）。
    let (_directory, _workspace, mut cx, wheel_down, viewport_bottom) =
        overflowing_agent_sidebar(cx);
    wheel_down(&mut cx, 40);
    let last_tab = tab_bounds("sidebar-tab-19", &mut cx);
    let pinned = tab_bounds("sidebar-recent-toggle", &mut cx);
    assert!(
        last_tab.bottom() <= viewport_bottom(&mut cx) + px(0.5),
        "the last task clears the list viewport"
    );
    assert!(
        last_tab.bottom() <= pinned.origin.y,
        "the pinned recent header sits below the last task"
    );
}

#[gpui::test]
fn scrolling_to_the_bottom_shows_the_last_recent_task_in_full(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx, wheel_down, viewport_bottom) =
        overflowing_agent_sidebar(cx);
    // 展开最近任务（每项目封顶 10 条）：列表末尾换成最近任务条目，滚到底
    // 最后一条同样要完整。
    workspace.update(&mut cx, |workspace, cx| {
        let now = std::time::SystemTime::now();
        let mut sessions = Vec::new();
        for (project, prefix) in [("D--big-alpha", "s-a-"), (r"D:\big-beta", "s-b-")] {
            for index in 0..10 {
                sessions.push(crate::ai_sessions::AiSession::test_session_at(
                    crate::ai_sessions::AiSessionSource::Claude,
                    &format!("{prefix}{index}"),
                    "任务",
                    project,
                    now - std::time::Duration::from_secs((index as u64 + 1) * 60),
                ));
            }
        }
        workspace.recent_sessions.install_test_sessions(sessions);
        workspace.toggle_recent_sessions(cx);
        cx.notify();
    });
    cx.run_until_parked();
    redraw(&mut cx);
    // 展开态没有钉底分区头，默认窗口高度下末位窗口恰好放得下；把列表视口调到
    // 870px：旧口径（顶部行数套每个位置）末位窗口 13 行 890px 伸出 20px，
    // 修后末位窗口 12 行 818px。
    let chrome =
        900.0 - f32::from(workspace.read_with(&cx, |workspace, _| workspace.tabs_viewport_h));
    cx.simulate_resize(gpui::size(px(1280.0), px(chrome + 870.0)));
    cx.run_until_parked();
    redraw(&mut cx);
    wheel_down(&mut cx, 80);
    let last_recent = tab_bounds("recent-session-s-b-9", &mut cx);
    assert!(
        last_recent.bottom() <= viewport_bottom(&mut cx) + px(0.5),
        "the last recent task clears the list viewport"
    );
}

#[gpui::test]
fn section_header_hairlines_fill_the_row(cx: &mut TestAppContext) {
    use nebula_settings::TabsPositionName;

    let (_directory, workspace, mut cx) = open_workspace(1, cx);
    enable_agent_sidebar(&mut cx);
    click_tab("top-tab-0", &mut cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = TabsPositionName::Sidebar;
        workspace.sync_settings_layout(false);
        cx.notify();
    });
    cx.run_until_parked();
    redraw(&mut cx);
    for (header_selector, line_selector, reaches_right_edge) in [
        ("sidebar-tabs-toggle", "sidebar-tabs-hairline", false),
        ("sidebar-recent-toggle", "sidebar-recent-hairline", true),
    ] {
        let header = tab_bounds(header_selector, &mut cx);
        let line = tab_bounds(line_selector, &mut cx);
        assert_eq!(f32::from(line.size.height), 1.0, "{line_selector} is a hairline");
        assert!(
            line.origin.x > header.origin.x + px(40.0),
            "{line_selector} starts right of the chevron/title/count"
        );
        if reaches_right_edge {
            // 无动作钮的分区：线直达右缘。
            assert!(
                line.right() >= header.right() - px(2.0),
                "{line_selector} fills the remaining row width"
            );
        } else {
            // 悬停动作钮常驻占位：线在钮区前收尾。
            assert!(
                line.right() < header.right() - px(10.0),
                "{line_selector} stops before the action buttons"
            );
        }
        assert!(
            line.origin.y >= header.origin.y && line.bottom() <= header.bottom(),
            "{line_selector} stays inside the header row"
        );
    }
}

#[gpui::test]
fn sidebar_groups_tabs_under_a_collapsible_header(cx: &mut TestAppContext) {
    use nebula_settings::TabsPositionName;

    let (_directory, workspace, mut cx) = open_workspace(3, cx);
    enable_agent_sidebar(&mut cx);
    click_tab("top-tab-0", &mut cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = TabsPositionName::Sidebar;
        workspace.sync_settings_layout(false);
        cx.notify();
    });
    cx.run_until_parked();
    // 非终端 tab（代码/文档）都归「工作区」兜底组：组头在条目上方、矮一档，
    // 条目保持两行高度与统一节距。
    let header = tab_bounds("sidebar-group-workspace", &mut cx);
    let first = tab_bounds("sidebar-tab-0", &mut cx);
    let second = tab_bounds("sidebar-tab-1", &mut cx);
    assert_eq!(f32::from(header.size.height), 26.0);
    // 折叠箭头固定最左槽，项目名（[] 包裹）紧随其后、不越出行宽。
    let chevron = tab_bounds("sidebar-group-chevron-workspace", &mut cx);
    let name = tab_bounds("sidebar-group-name-workspace", &mut cx);
    assert!(chevron.right() <= name.left(), "chevron sits leftmost in the group header");
    assert!(name.right() <= header.right());
    assert!(header.bottom() <= first.origin.y, "group header sits above its entries");
    let entry_h = task_groups::sidebar_entry_height(&task_groups::RowMetrics::new(
        nebula_settings::DensityName::Standard,
        15.0,
    ));
    assert_eq!(f32::from(first.size.height), entry_h);
    assert_eq!(f32::from(second.top() - first.top()), entry_h + 8.0);
    // 目录树线：一级竖线对齐组头折叠箭头中心；任务肘形横臂指向图标列左缘
    // 前 4px（T 字横杠，与摘要肘形同一呼吸间距）；摘要悬挂竖线 + 肘形横臂
    // 指向摘要首行文字。
    let l1 = tab_bounds("sidebar-guide-l1-0-0", &mut cx);
    let elbow = tab_bounds("sidebar-guide-elbow-0-0", &mut cx);
    let sumv = tab_bounds("sidebar-guide-sumv-0-0", &mut cx);
    let sume = tab_bounds("sidebar-guide-sume-0-0", &mut cx);
    assert!(
        (f32::from(l1.origin.x - header.origin.x) - task_groups::TREE_X_L1).abs() <= 1.0,
        "level-one guide aligns under the group chevron"
    );
    assert!(
        (f32::from(l1.size.width) - task_groups::GUIDE_THICKNESS).abs() <= 0.5,
        "guides are 2px thick"
    );
    assert!(
        elbow.origin.y > first.origin.y && elbow.bottom() < first.origin.y + px(30.0),
        "elbow sits on the first line band of the entry"
    );
    assert!(
        (f32::from(elbow.right() - header.origin.x) - (task_groups::tree_icon_left() - 4.0)).abs()
            <= 1.0,
        "elbow arm reaches 4px short of the entry icon column"
    );
    assert!(
        (f32::from(sumv.origin.x - header.origin.x) - task_groups::TREE_X_L2).abs() <= 1.0
            && f32::from(sumv.size.height) > f32::from(sumv.size.width),
        "summary hanger is a vertical at the second level"
    );
    assert!(
        sume.origin.y > first.origin.y + px(entry_h - 36.0)
            && sume.bottom() < first.bottom() - px(4.0),
        "summary elbow points at the summary's first line"
    );
    assert!(
        (f32::from(sume.right() - header.origin.x) - (task_groups::tree_text_left() - 4.0)).abs()
            <= 1.0
            && f32::from(sume.size.width) > f32::from(sume.size.height),
        "summary elbow arm runs into the summary text"
    );
    // 点击条目底部带（滚动测试同款命中点）仍激活对应 tab。
    let point = gpui::point(second.left() + px(8.0), second.bottom() - px(2.0));
    cx.simulate_click(point, Modifiers::default());
    cx.run_until_parked();
    workspace.read_with(&cx, |workspace, _| assert_eq!(workspace.active, 1));
    // 点组头折叠：条目行消失，组头留在原处；再点展开恢复。
    // （测试环境对组头 on_click 的合成点击不稳定——见行内注释——此处
    // 直接驱动 toggle 验证折叠渲染路径本身。）
    workspace.update(&mut cx, |workspace, cx| {
        workspace.toggle_sidebar_group("workspace".into(), cx);
    });
    cx.run_until_parked();
    cx.run_until_parked();
    workspace.read_with(&cx, |workspace, _| {
        assert!(
            !workspace.sidebar_groups.collapsed.is_empty(),
            "clicking the header must record the collapse"
        );
        assert!(workspace.sidebar_groups.collapsed.values().all(|collapsed| *collapsed));
    });
    let header_again = tab_bounds("sidebar-group-workspace", &mut cx);
    assert!(cx.debug_bounds("sidebar-tab-0").is_none(), "collapsed group hides its entries");
    workspace.update(&mut cx, |workspace, cx| {
        workspace.toggle_sidebar_group("workspace".into(), cx);
    });
    cx.run_until_parked();
    tab_bounds("sidebar-group-workspace", &mut cx);
    assert!(cx.debug_bounds("sidebar-tab-0").is_some(), "expanding brings the entries back");
}

/// 分组头分支 chip 的悬浮命中分两级（用户 10-20 裁定）：鼠标在分支名上 →
/// 完整分支名；同一行其余位置 → 行级「折叠分组」默认。本地组与 SSH 主机下
/// 的项目子组共用 `render_group_header`，两条入口各验一遍。
#[gpui::test]
fn sidebar_group_branch_chip_hovers_the_full_branch_name(cx: &mut TestAppContext) {
    use crate::gpui_shell::terminal::view::TerminalLaunch;
    use nebula_settings::TabsPositionName;
    use nebula_split::SplitTree;

    let directory = tempfile::tempdir().unwrap();
    // 绝对路径指向不存在的程序：绕过 PATH 查找，永不启动真实 shell（同
    // rename 测试的 fixture）。
    let missing_shell = directory.path().join("pebrel-test-missing-shell");
    let repo = directory.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let repo_str = repo.to_string_lossy().into_owned();
    let branch: &'static str = "feature/sidebar-tree-branch-hover";
    let hub = crate::runtime_api::RuntimeHub::new();
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::gpui_shell::init(cx, Default::default());
        cx.set_global(crate::gpui_shell::config::Settings::load(nebula_settings::ThemeName::Nord));
        windowing::initialize(cx, hub.clone());
    });
    let mut workspace_out = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            let mut workspace = NebulaWorkspace::new(
                window,
                None,
                None,
                1,
                hub,
                windowing::WorkspaceStartup::Empty,
                windowing::WindowRole::Regular,
                cx,
            );
            // 本地组：cwd 成组，项目身份（根+分支）直接进缓存——渲染路径只读
            // 内存，git 探测只发生在事件路径。
            let local = workspace.new_pane(
                (80, 24),
                TerminalLaunch::Local {
                    cwd: Some(repo.clone()),
                    shell: Some(nebula_terminal::tty::Shell::new(
                        missing_shell.to_string_lossy().into_owned(),
                        vec![],
                    )),
                    shell_name: None,
                },
                None,
                window,
                cx,
            );
            local.view.update(cx, |view, _| {
                view.cwd = repo_str.clone();
            });
            workspace.project_group_cache.insert(
                repo_str.clone(),
                task_groups::LocalProject {
                    root: repo_str.clone().into(),
                    branch: Some(branch.into()),
                },
            );
            let local_id = local.id;
            workspace.insert_tab_at(
                0,
                WorkspaceTab::Terminal {
                    panes: vec![local],
                    tree: SplitTree::leaf(local_id),
                    focused: local_id,
                    zoomed: false,
                    broadcast: false,
                },
                TabMeta::default(),
            );
            // SSH 组：远端连接在后台必然失败，行模型照常从内存字段派生（同
            // ssh_sidebar_group_tests 的 fixture）。
            let ssh = workspace.new_pane(
                (80, 24),
                TerminalLaunch::Ssh {
                    destination: "build@example.test".into(),
                    cwd: None,
                    resume_target: None,
                },
                None,
                window,
                cx,
            );
            ssh.view.update(cx, |view, _| {
                view.git_root = "/srv/work/pebrel".into();
                view.cwd = "/srv/work/pebrel".into();
                view.branch = branch.into();
            });
            let ssh_id = ssh.id;
            workspace.insert_tab_at(
                1,
                WorkspaceTab::Terminal {
                    panes: vec![ssh],
                    tree: SplitTree::leaf(ssh_id),
                    focused: ssh_id,
                    zoomed: false,
                    broadcast: false,
                },
                TabMeta::default(),
            );
            workspace
        });
        workspace_out = Some(workspace.clone());
        Root::new(workspace, window, cx)
    });
    let workspace = workspace_out.unwrap();
    // add_window_view 借出的是 &mut VisualTestContext；clone 成持有值再
    // 作为本测试的驱动句柄（同 open_workspace 的返回形态）。
    let mut cx = window.clone();
    cx.simulate_resize(gpui::size(px(1280.0), px(900.0)));
    enable_agent_sidebar(&mut cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = TabsPositionName::Sidebar;
        workspace.sync_settings_layout(false);
        cx.notify();
    });
    cx.run_until_parked();

    // GPUI 测试 selector 只收 &'static str；本地组键带临时目录路径，泄漏成
    // 'static（同 rename fixture 的先例）。
    let local_chip: &'static str =
        Box::leak(format!("sidebar-group-branch-{repo_str}").into_boxed_str());
    let local_name: &'static str =
        Box::leak(format!("sidebar-group-name-{repo_str}").into_boxed_str());
    let ssh_chip: &'static str = "sidebar-group-branch-ssh:build@example.test|/srv/work/pebrel";

    // 本地组与 SSH 子组的分支 chip 都渲染（同一渲染函数，两条入口）。
    let local_chip_bounds = tab_bounds(local_chip, &mut cx);
    let ssh_chip_bounds = tab_bounds(ssh_chip, &mut cx);

    // tooltip 的默认 500ms 显示延迟走测试虚拟时钟：移动指针 → 推进时钟 →
    // 泵完任务 → 重画一帧（tooltip 是窗口覆盖层，画帧时才进 debug_bounds）。
    // advance 传 0 表示按各 tooltip 自己的延迟推进到「该显示的都显示了」。
    let hover_for = |cx: &mut VisualTestContext,
                     point: gpui::Point<gpui::Pixels>,
                     advance: std::time::Duration| {
        cx.simulate_mouse_move(point, None, Modifiers::default());
        cx.executor().advance_clock(advance);
        cx.run_until_parked();
        redraw(cx);
    };
    let hover = |cx: &mut VisualTestContext, point: gpui::Point<gpui::Pixels>| {
        hover_for(cx, point, std::time::Duration::from_millis(600));
    };

    // 共享时钟（用户 2026-11-09 裁定）：chip 不再有独立的零延迟提示，与
    // 行级共用同一 500ms 驻留——到期前行上任何位置都不显示。
    hover_for(&mut cx, local_chip_bounds.center(), std::time::Duration::from_millis(100));
    assert!(
        cx.debug_bounds("sidebar-group-branch-tip").is_none(),
        "the branch tooltip waits for the shared 500ms dwell"
    );
    assert!(
        cx.debug_bounds("sidebar-group-tip").is_none(),
        "the row-level collapse tooltip also waits for the same dwell"
    );

    // 驻留到期：chip 上给完整分支名，行级默认让位。
    hover(&mut cx, local_chip_bounds.center());
    assert!(
        cx.debug_bounds("sidebar-group-branch-tip").is_some(),
        "hovering the branch chip shows the full-branch tooltip"
    );
    assert!(
        cx.debug_bounds("sidebar-group-tip").is_none(),
        "the row-level collapse tooltip yields to the chip"
    );

    // 同一行其他位置（项目名）：行级「折叠分组」默认回归，分支提示让位。
    let name_point = tab_bounds(local_name, &mut cx).center();
    hover(&mut cx, name_point);
    assert!(
        cx.debug_bounds("sidebar-group-branch-tip").is_none(),
        "the branch tooltip yields once the pointer leaves the chip"
    );
    assert!(
        cx.debug_bounds("sidebar-group-tip").is_some(),
        "hovering elsewhere on the header keeps the collapse tooltip"
    );

    // 驻留已满足后内容跟随指针位置即时切换（共享时钟，无二次等待）：
    // name→chip 立即变分支名，chip→name 立即恢复行级默认。
    hover_for(&mut cx, local_chip_bounds.center(), std::time::Duration::ZERO);
    assert!(
        cx.debug_bounds("sidebar-group-branch-tip").is_some(),
        "switches to the full-branch tooltip instantly once the dwell is satisfied"
    );
    assert!(
        cx.debug_bounds("sidebar-group-tip").is_none(),
        "the collapse tooltip yields the instant the pointer enters the chip"
    );
    hover_for(&mut cx, name_point, std::time::Duration::ZERO);
    assert!(
        cx.debug_bounds("sidebar-group-branch-tip").is_none(),
        "the branch tooltip yields the instant the pointer leaves the chip"
    );
    assert!(
        cx.debug_bounds("sidebar-group-tip").is_some(),
        "the collapse tooltip restores instantly elsewhere on the header"
    );

    // 早划入：行内先停 100ms 再上 chip，驻留照常累计满 500ms 即给分支名
    //（分支内容不重新起算 chip 驻留）。先移到 SSH 组行重置本行 tooltip
    //（驻留已满足的 Visible 状态不会重新计时）。
    hover_for(&mut cx, ssh_chip_bounds.center(), std::time::Duration::ZERO);
    hover_for(&mut cx, name_point, std::time::Duration::from_millis(100));
    hover_for(&mut cx, local_chip_bounds.center(), std::time::Duration::from_millis(400));
    assert!(
        cx.debug_bounds("sidebar-group-branch-tip").is_some(),
        "the shared dwell counts time hovered anywhere on the row"
    );
    assert!(
        cx.debug_bounds("sidebar-group-tip").is_none(),
        "no collapse-tooltip interlude on the way into the chip"
    );

    // SSH 主机下的项目子组同规则。本步从本地 chip 直接移到 SSH chip，同时
    // 守住两个 chip 的一次性转移：后派发的 false 不得覆盖新 chip 的键。
    hover(&mut cx, ssh_chip_bounds.center());
    assert!(
        cx.debug_bounds("sidebar-group-branch-tip").is_some(),
        "ssh project subgroups share the same branch tooltip"
    );

    // 未截断的分支（用户 10-23 需求）：chip **不挂**提示——空提示会占掉
    // 显示位压住行级默认，必须不挂才是「恢复原样」；行级「折叠分组」
    // 在 chip 上照常出现。
    workspace.update(&mut cx, |workspace, cx| {
        workspace.project_group_cache.insert(
            repo_str.clone(),
            task_groups::LocalProject {
                root: repo_str.clone().into(),
                branch: Some("main".into()),
            },
        );
        cx.notify();
    });
    cx.run_until_parked();
    let short_chip_bounds = tab_bounds(local_chip, &mut cx);
    hover(&mut cx, short_chip_bounds.center());
    assert!(
        cx.debug_bounds("sidebar-group-branch-tip").is_none(),
        "a branch chip that fits shows no tooltip"
    );
    assert!(
        cx.debug_bounds("sidebar-group-tip").is_some(),
        "the row-level collapse tooltip is restored on a non-truncated chip"
    );
}

#[gpui::test]
fn ai_agent_sidebar_toggle_switches_renderers(cx: &mut TestAppContext) {
    // Windows test host font metrics break the grouped-section hairline probe;
    // Linux CI owns this regression（运行时跳过不占 platform cfg 预算）。
    if std::env::consts::OS == "windows" {
        return;
    }
    let (_directory, workspace, mut cx) = open_workspace(2, cx);
    click_tab("top-tab-0", &mut cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = nebula_settings::TabsPositionName::Sidebar;
        workspace.sync_settings_layout(false);
        cx.notify();
    });
    cx.run_until_parked();

    // 默认关：经典扁平列表——条目行在，没有分组头与分组段头的 hairline。
    // 经典列表的 TABS 卷帘折叠（分区头 + `tabs_section_collapsed`）已随上游
    // v2.6.6 整体移除，该状态现在只属于分支的分组树。
    redraw(&mut cx);
    assert!(cx.debug_bounds("sidebar-tab-0").is_some(), "classic rows render");
    assert!(cx.debug_bounds("sidebar-tabs-hairline").is_none(), "no grouped section hairline");
    assert!(cx.debug_bounds("sidebar-group-name-workspace").is_none(), "no group header");

    // 开启：分组样式——组头与 hairline 出现，条目行回归（折叠状态由两个
    // 分区各自持有，切开关不清空）。
    enable_agent_sidebar(&mut cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_section_collapsed = false;
        cx.notify();
    });
    cx.run_until_parked();
    redraw(&mut cx);
    assert!(cx.debug_bounds("sidebar-group-name-workspace").is_some(), "group header renders");
    assert!(cx.debug_bounds("sidebar-tabs-hairline").is_some(), "section hairline renders");
    assert!(cx.debug_bounds("sidebar-tab-0").is_some(), "grouped rows render");
}

/// `tab_close_recent`（用户 2026-12-09 裁定）的公共前置：打开 4 个标签，按
/// 给定顺序点过去、停在最后一个上，并按参数热切换两个开关。停在 1 号时关掉
/// 它：上游下标规则落到原 2 号（关闭后下标 1），「上次访问」是倒数第二个。
fn open_workspace_visited_in_order(
    order: &[usize],
    agent_sidebar: bool,
    tab_close_recent: bool,
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<NebulaWorkspace>, VisualTestContext) {
    let (directory, workspace, mut cx) = open_workspace(4, cx);
    cx.update(|_, cx| {
        let mut settings = baseline_settings();
        settings.ai_agent_sidebar = agent_sidebar;
        settings.tab_close_recent = tab_close_recent;
        cx.set_global(settings);
    });
    cx.run_until_parked();
    for ix in order {
        click_tab(format!("top-tab-{ix}").leak(), &mut cx);
    }
    (directory, workspace, cx)
}

fn close_tab(workspace: &Entity<NebulaWorkspace>, ix: usize, cx: &mut VisualTestContext) {
    workspace.update_in(cx, |workspace, window, cx| workspace.close_tab(ix, window, cx));
    cx.run_until_parked();
}

fn active_tab(workspace: &Entity<NebulaWorkspace>, cx: &VisualTestContext) -> usize {
    workspace.read_with(cx, |workspace, _| workspace.active)
}

/// 出厂默认关：落点仍是上游的下标规则（相邻标签补位）。
#[gpui::test]
fn closing_the_active_tab_keeps_the_adjacent_tab_by_default(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) =
        open_workspace_visited_in_order(&[3, 0, 1], false, false, cx);
    assert_eq!(active_tab(&workspace, &cx), 1);
    close_tab(&workspace, 1, &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 1, "原 2 号补位");
}

/// 开启后回到上次访问的标签；关后台标签时当前标签不动。
#[gpui::test]
fn closing_the_active_tab_returns_to_the_last_visited_tab(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) =
        open_workspace_visited_in_order(&[3, 0, 1], false, true, cx);
    close_tab(&workspace, 1, &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 0, "上次访问的是 0 号，不是补位的原 2 号");
    // 剩 [0, 原 2 号, 原 3 号]。再切到原 2 号，让「上次访问」重新指向 0 号：
    // 此时关后台标签（原 3 号）若误按访问次序选落点，会跳回 0 号。
    click_tab("top-tab-1", &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 1);
    close_tab(&workspace, 2, &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 1, "关后台标签不动当前标签");
}

/// 分组树侧栏的 reveal 分支不走经典行模型，访问次序同样要记。期望落点取原
/// 3 号而不是 0 号：夹具首帧的外观回调会按当时仍是经典侧栏的全局设置给 0 号
/// 打过点，拿 0 号当期望值的话，去掉分组分支的打点测试也照过。
#[gpui::test]
fn grouped_sidebar_also_remembers_the_last_visited_tab(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) =
        open_workspace_visited_in_order(&[0, 3, 1], true, true, cx);
    close_tab(&workspace, 1, &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 2, "原 3 号（关闭后下标 2），不是补位的原 2 号");
}

/// 分组侧栏的 reveal 不写回经典口径（2026-11-06 修复）：`tabs_scroll` 在
/// 分组模式是行索引（含分区头/组头），旧实现按经典均匀窗口（任务索引）
/// 钳制写回，会把用户滚到的位置拉回任务口径上限——点击可见任务滚动条也
/// 向上跳。修复后分组模式只置 pending：滚动位置纹丝不动，render 侧
/// `rows_window` 换算；滚出窗口的任务仍按行口径滚入。
#[gpui::test]
fn agent_sidebar_reveal_keeps_user_scroll_and_reveals_out_of_window(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = open_workspace(6, cx);
    enable_agent_sidebar(&mut cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = nebula_settings::TabsPositionName::Sidebar;
        workspace.sync_settings_layout(false);
        // 模拟 render 探针量得的小视口（约 2 行）与用户滚到列表深处的
        // 行口径位置。行模型：组头 26 + 6×条目（「当前任务」分区头钉在列表
        // 外，不占行）；经典口径的 max（6 任务 − 3 可见 = 3）与本侧行口径 3
        // 巧合同值时旧 bug 不显，故取 show=2 的视口让两口径上限分开
        // （行 max 5 > 任务 max 3）。
        workspace.tabs_viewport_h = 120.0;
        workspace.tabs_scroll = 3;
        // 点击可见任务（Tab2 在窗口行 [3,5) 内）：滚动位置必须保持。
        workspace.active = 2;
        workspace.reveal_active_tab(cx);
        assert_eq!(workspace.tabs_scroll, 3, "no legacy write-back in grouped mode");
        assert!(workspace.tabs_scroll_pending_reveal, "reveal deferred to render");
        let rows = workspace.sidebar_list_rows(cx);
        let (heights, _) = workspace.rows_geometry(&rows, cx);
        assert_eq!(
            workspace.rows_window(&rows, &heights).scroll,
            3,
            "visible click keeps the window"
        );
        // 激活滚出窗口上方的任务：pending 在 render 侧按行口径对齐该行。
        workspace.active = 0;
        workspace.reveal_active_tab(cx);
        assert_eq!(workspace.tabs_scroll, 3, "still no legacy write-back");
        let rows = workspace.sidebar_list_rows(cx);
        let (heights, _) = workspace.rows_geometry(&rows, cx);
        assert_eq!(
            workspace.rows_window(&rows, &heights).scroll,
            1,
            "out-of-window active reveals"
        );
    });
}

/// 三个本地项目组、每组两个任务的 AI Agent 侧栏（真实控件，供置顶 / 整组
/// 拖动测试，用户 2026-12-08 裁定）。项目身份直接进缓存——渲染路径只读
/// 内存，git 探测不参与。
fn sidebar_with_three_project_groups(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<NebulaWorkspace>, VisualTestContext) {
    use crate::gpui_shell::terminal::view::TerminalLaunch;
    use nebula_settings::TabsPositionName;
    use nebula_split::SplitTree;

    let directory = tempfile::tempdir().unwrap();
    // 绝对路径指向不存在的程序：绕过 PATH 查找，永不启动真实 shell。
    let missing_shell = directory.path().join("pebrel-test-missing-shell");
    let hub = crate::runtime_api::RuntimeHub::new();
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::gpui_shell::init(cx, Default::default());
        windowing::initialize(cx, hub.clone());
    });
    let mut workspace_out = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            let mut workspace = NebulaWorkspace::new(
                window,
                None,
                None,
                1,
                hub,
                windowing::WorkspaceStartup::Empty,
                windowing::WindowRole::Regular,
                cx,
            );
            for name in ["alpha", "beta", "gamma"] {
                let repo = directory.path().join(name);
                std::fs::create_dir_all(&repo).unwrap();
                let repo_str = repo.to_string_lossy().into_owned();
                for _ in 0..2 {
                    let pane = workspace.new_pane(
                        (80, 24),
                        TerminalLaunch::Local {
                            cwd: Some(repo.clone()),
                            shell: Some(nebula_terminal::tty::Shell::new(
                                missing_shell.to_string_lossy().into_owned(),
                                vec![],
                            )),
                            shell_name: None,
                        },
                        None,
                        window,
                        cx,
                    );
                    pane.view.update(cx, |view, _| view.cwd = repo_str.clone());
                    let pane_id = pane.id;
                    workspace.insert_tab_at(
                        workspace.tabs.len(),
                        WorkspaceTab::Terminal {
                            panes: vec![pane],
                            tree: SplitTree::leaf(pane_id),
                            focused: pane_id,
                            zoomed: false,
                            broadcast: false,
                        },
                        TabMeta::default(),
                    );
                }
                workspace.project_group_cache.insert(
                    repo_str.clone(),
                    task_groups::LocalProject { root: repo_str.clone().into(), branch: None },
                );
            }
            workspace
        });
        workspace_out = Some(workspace.clone());
        Root::new(workspace, window, cx)
    });
    let workspace = workspace_out.unwrap();
    let mut cx = window.clone();
    cx.simulate_resize(gpui::size(px(1280.0), px(900.0)));
    enable_agent_sidebar(&mut cx);
    workspace.update(&mut cx, |workspace, cx| {
        workspace.tabs_position = TabsPositionName::Sidebar;
        workspace.sync_settings_layout(false);
        cx.notify();
    });
    cx.run_until_parked();
    (directory, workspace, cx)
}

/// 项目组的键（仓库路径）。GPUI 测试 selector 只收 `&'static str`，泄漏成
/// 'static（同分支 chip 用例的先例）。
fn project_group_key(directory: &tempfile::TempDir, name: &str) -> &'static str {
    Box::leak(directory.path().join(name).to_string_lossy().into_owned().into_boxed_str())
}

fn group_selector(prefix: &str, key: &str) -> &'static str {
    Box::leak(format!("{prefix}{key}").into_boxed_str())
}

/// 侧栏项目组的显示顺序（只取组头）。
fn group_order(workspace: &Entity<NebulaWorkspace>, cx: &mut VisualTestContext) -> Vec<String> {
    workspace.read_with(cx, |workspace, cx| {
        workspace
            .sidebar_list_rows(cx)
            .into_iter()
            .filter_map(|row| match row {
                task_groups::SidebarRow::GroupHeader { key, .. } => Some(key.to_string()),
                _ => None,
            })
            .collect()
    })
}

#[gpui::test]
fn group_pin_button_sits_right_of_the_count_and_floats_the_group_to_the_top(
    cx: &mut TestAppContext,
) {
    let (directory, workspace, mut cx) = sidebar_with_three_project_groups(cx);
    let (alpha, beta, gamma) = (
        project_group_key(&directory, "alpha"),
        project_group_key(&directory, "beta"),
        project_group_key(&directory, "gamma"),
    );
    assert_eq!(group_order(&workspace, &mut cx), vec![alpha, beta, gamma]);

    // 置顶钮在计数右侧、同一行。
    let count = tab_bounds(group_selector("sidebar-group-count-", beta), &mut cx);
    let pin = tab_bounds(group_selector("sidebar-group-pin-", beta), &mut cx);
    assert!(pin.origin.x >= count.right(), "the pin sits right of the count");
    assert!(
        pin.origin.y < count.bottom() && pin.bottom() > count.origin.y,
        "the pin shares the header row with the count"
    );

    // 点置顶：整组浮到最上（任务跟着组走）；再点：回原位。
    click_tab(group_selector("sidebar-group-pin-", beta), &mut cx);
    assert_eq!(group_order(&workspace, &mut cx), vec![beta, alpha, gamma]);
    assert!(
        tab_bounds("sidebar-tab-2", &mut cx).origin.y
            < tab_bounds("sidebar-tab-0", &mut cx).origin.y,
        "beta's tasks move up with their group"
    );
    click_tab(group_selector("sidebar-group-pin-", beta), &mut cx);
    assert_eq!(group_order(&workspace, &mut cx), vec![alpha, beta, gamma]);

    // 两个组置顶：后点的排上面。
    click_tab(group_selector("sidebar-group-pin-", alpha), &mut cx);
    click_tab(group_selector("sidebar-group-pin-", gamma), &mut cx);
    assert_eq!(group_order(&workspace, &mut cx), vec![gamma, alpha, beta]);
}

#[gpui::test]
fn group_pin_button_shows_its_tooltip_on_the_shared_header_clock(cx: &mut TestAppContext) {
    let (directory, _workspace, mut cx) = sidebar_with_three_project_groups(cx);
    let beta = project_group_key(&directory, "beta");
    let pin = tab_bounds(group_selector("sidebar-group-pin-", beta), &mut cx).center();
    let name = tab_bounds(group_selector("sidebar-group-name-", beta), &mut cx).center();
    let hover_for = |cx: &mut VisualTestContext,
                     point: gpui::Point<gpui::Pixels>,
                     advance: std::time::Duration| {
        cx.simulate_mouse_move(point, None, Modifiers::default());
        cx.executor().advance_clock(advance);
        cx.run_until_parked();
        redraw(cx);
    };

    // 与分支名提示同一套共享时钟（用户 2026-12-08 裁定）：驻留 500ms 到期前
    // 不显示，到期后置顶钮上给「置顶」，行级默认让位。
    hover_for(&mut cx, pin, std::time::Duration::from_millis(100));
    assert!(
        cx.debug_bounds("sidebar-group-pin-tip").is_none(),
        "the pin tooltip waits for the shared 500ms dwell"
    );
    hover_for(&mut cx, pin, std::time::Duration::from_millis(600));
    assert!(
        cx.debug_bounds("sidebar-group-pin-tip").is_some(),
        "hovering the pin shows the pin tooltip"
    );
    assert!(
        cx.debug_bounds("sidebar-group-tip").is_none(),
        "the row-level collapse tooltip yields to the pin"
    );

    // 驻留已满足：移到项目名上立即恢复行级默认，回到钮上立即再切。
    hover_for(&mut cx, name, std::time::Duration::ZERO);
    assert!(
        cx.debug_bounds("sidebar-group-tip").is_some()
            && cx.debug_bounds("sidebar-group-pin-tip").is_none(),
        "leaving the pin restores the collapse tooltip instantly"
    );
    hover_for(&mut cx, pin, std::time::Duration::ZERO);
    assert!(
        cx.debug_bounds("sidebar-group-pin-tip").is_some()
            && cx.debug_bounds("sidebar-group-tip").is_none(),
        "re-entering the pin switches back instantly"
    );
}

#[gpui::test]
fn dragging_a_group_header_only_lands_on_group_boundaries(cx: &mut TestAppContext) {
    let (directory, workspace, mut cx) = sidebar_with_three_project_groups(cx);
    let (alpha, beta, gamma) = (
        project_group_key(&directory, "alpha"),
        project_group_key(&directory, "beta"),
        project_group_key(&directory, "gamma"),
    );
    assert_eq!(group_order(&workspace, &mut cx), vec![alpha, beta, gamma]);

    // 按在 beta 组头上、下移 10px（过 4px 阈值）：拖动激活，全窗罩层接管指针。
    let press = tab_bounds(group_selector("sidebar-group-", beta), &mut cx).center();
    cx.simulate_mouse_down(press, MouseButton::Left, Modifiers::default());
    let nudged = gpui::point(press.x, press.y + px(10.0));
    cx.simulate_mouse_move(nudged, Some(MouseButton::Left), Modifiers::default());
    cx.run_until_parked();
    redraw(&mut cx);
    assert!(
        workspace.read_with(&cx, |workspace, _| workspace.sidebar_groups.group_drag_active()),
        "moving past the threshold activates the group drag"
    );

    // 指到 gamma 组内第一条任务的正中：指示线仍只在组边界——gamma 之前，
    // 不在 gamma 的组头与任务之间。
    let first_gamma_task = tab_bounds("sidebar-tab-4", &mut cx).center();
    cx.simulate_mouse_move(first_gamma_task, Some(MouseButton::Left), Modifiers::default());
    redraw(&mut cx);
    let line = tab_bounds("sidebar-group-drop-line", &mut cx);
    let beta_last_task = tab_bounds("sidebar-tab-3", &mut cx);
    let gamma_header = tab_bounds(group_selector("sidebar-group-", gamma), &mut cx);
    assert!(
        line.origin.y >= beta_last_task.bottom()
            && line.bottom() <= gamma_header.origin.y + px(0.5),
        "the line sits on the boundary before the gamma group, never inside it"
    );
    assert_eq!(f32::from(line.size.height), 2.0, "a thin bright rule");

    // 越过 gamma 的中点（第二条任务上）：线落到整组之后；松手才提交顺序。
    let second_gamma_task = tab_bounds("sidebar-tab-5", &mut cx).center();
    cx.simulate_mouse_move(second_gamma_task, Some(MouseButton::Left), Modifiers::default());
    redraw(&mut cx);
    assert_eq!(
        group_order(&workspace, &mut cx),
        vec![alpha, beta, gamma],
        "nothing moves before release"
    );
    let line = tab_bounds("sidebar-group-drop-line", &mut cx);
    assert!(
        line.origin.y > tab_bounds("sidebar-tab-5", &mut cx).bottom(),
        "the line moved below the whole gamma group"
    );
    cx.simulate_mouse_up(second_gamma_task, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    redraw(&mut cx);
    assert_eq!(group_order(&workspace, &mut cx), vec![alpha, gamma, beta]);
    assert!(
        workspace.read_with(&cx, |workspace, _| workspace.sidebar_groups.group_drag.is_none()),
        "release clears the drag"
    );
    assert!(cx.debug_bounds("sidebar-group-drop-line").is_none(), "no line after release");
    // 拖动不误触点击语义：三个组都还展开（6 条任务行）。
    assert_eq!(
        workspace.read_with(&cx, |workspace, cx| workspace
            .sidebar_list_rows(cx)
            .iter()
            .filter(|row| matches!(row, task_groups::SidebarRow::Tab { .. }))
            .count()),
        6
    );
}

// ---- 分组侧栏的滚动基准（用户 2026-12-09 报）：render 回写、折叠回退与
// ---- 删除锚定。行号口径：组头为行 0，任务 ix 在行 ix + 1。

/// render 回写合同：持久基准 `tabs_scroll` 等于当前实际生效的窗口起点。
/// 先重画一帧，让 prepaint 的回写落地。
fn assert_scroll_baseline_synced(workspace: &Entity<NebulaWorkspace>, cx: &mut VisualTestContext) {
    redraw(cx);
    let (stored, window) = workspace.read_with(cx, |workspace, cx| {
        let rows = workspace.sidebar_list_rows(cx);
        let (heights, _) = workspace.rows_geometry(&rows, cx);
        (workspace.tabs_scroll, workspace.rows_window(&rows, &heights).scroll)
    });
    assert_eq!(stored, window, "tabs_scroll tracks the rendered window");
}

/// 切到滚动窗口外的任务后（通知点击走同一入口 `activate_tab`），再点窗口里
/// 的另一个任务，列表不得移动：此前 render 的揭示结果不回写基准，下一次
/// reveal 以旧基准重算。锚点行在两个候选窗口里都可见，断言失败才是「位置
/// 变了」而不是「行不可见」。
#[gpui::test]
fn clicking_a_visible_task_after_an_out_of_window_activation_keeps_the_window(
    cx: &mut TestAppContext,
) {
    let (_directory, workspace, mut cx, _wheel_down, _viewport_bottom) =
        overflowing_agent_sidebar(cx);
    workspace.update_in(&mut cx, |workspace, window, cx| workspace.activate_tab(19, window, cx));
    cx.run_until_parked();
    let anchor = tab_bounds("sidebar-tab-17", &mut cx);
    click_tab("sidebar-tab-18", &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 18, "the click reaches the task row");
    assert_eq!(
        tab_bounds("sidebar-tab-17", &mut cx).origin,
        anchor.origin,
        "clicking a visible task must not move the list"
    );
    assert_scroll_baseline_synced(&workspace, &mut cx);
}

/// `tab_close_recent` 关掉当前任务、回到滚动窗口外的上次访问任务后，再点
/// 窗口里的另一个任务，列表不得移动。回退目标必须落在与旧基准不同的窗口：
/// 回退到列表顶部时旧基准恰好就是那个窗口，修复前也是绿的。
#[gpui::test]
fn clicking_a_visible_task_after_closing_to_an_out_of_window_tab_keeps_the_window(
    cx: &mut TestAppContext,
) {
    let (_directory, workspace, mut cx, _wheel_down, _viewport_bottom) =
        overflowing_agent_sidebar(cx);
    // 两个开关一起装：只装 `tab_close_recent` 会把 `ai_agent_sidebar` 复位成关。
    cx.update(|_, cx| {
        let mut settings = baseline_settings();
        settings.ai_agent_sidebar = true;
        settings.tab_close_recent = true;
        cx.set_global(settings);
    });
    cx.run_until_parked();
    // 访问次序 19 → 0：关掉 0 号回到 19 号（关闭后下标 18，在列表底部、窗口外）。
    for ix in [19, 0] {
        workspace
            .update_in(&mut cx, |workspace, window, cx| workspace.activate_tab(ix, window, cx));
        cx.run_until_parked();
    }
    close_tab(&workspace, 0, &mut cx);
    assert_eq!(
        active_tab(&workspace, &cx),
        18,
        "closing the active tab returns to the last visited one"
    );
    let anchor = tab_bounds("sidebar-tab-10", &mut cx);
    click_tab("sidebar-tab-14", &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 14, "the click reaches the task row");
    assert_eq!(
        tab_bounds("sidebar-tab-10", &mut cx).origin,
        anchor.origin,
        "clicking a visible task must not move the list"
    );
    assert_scroll_baseline_synced(&workspace, &mut cx);
}

/// 在 render 侧回写（而不是只在事件路径写回）的理由：reveal 之后视口再变，
/// render 重算的窗口仍要成为基准。视口压矮后基准跟上，再点可见任务不跳。
#[gpui::test]
fn resizing_after_an_out_of_window_activation_keeps_the_baseline_synced(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx, _wheel_down, _viewport_bottom) =
        overflowing_agent_sidebar(cx);
    workspace.update_in(&mut cx, |workspace, window, cx| workspace.activate_tab(19, window, cx));
    cx.run_until_parked();
    // 列表视口压到约 300px（组头 + 三个条目）。首帧按旧视口回写、探针按新
    // 高度钳制并 notify，第二帧才收敛，所以多画一帧。
    let chrome =
        900.0 - f32::from(workspace.read_with(&cx, |workspace, _| workspace.tabs_viewport_h));
    cx.simulate_resize(gpui::size(px(1280.0), px(chrome + 300.0)));
    cx.run_until_parked();
    redraw(&mut cx);
    assert_scroll_baseline_synced(&workspace, &mut cx);
    let anchor = tab_bounds("sidebar-tab-18", &mut cx);
    click_tab("sidebar-tab-17", &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 17, "the click reaches the task row");
    assert_eq!(
        tab_bounds("sidebar-tab-18", &mut cx).origin,
        anchor.origin,
        "clicking a visible task must not move the list"
    );
}

/// 关闭滚动窗口上方的后台任务：被删行之上的内容不得整体上移（删除锚定）。
/// 当前任务先落在窗口里，关后台标签触发的 reveal 才不会把列表拉走。
#[gpui::test]
fn closing_a_task_above_the_window_keeps_the_visible_rows_in_place(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx, wheel_down, _viewport_bottom) =
        overflowing_agent_sidebar(cx);
    workspace.update_in(&mut cx, |workspace, window, cx| workspace.activate_tab(10, window, cx));
    cx.run_until_parked();
    // 滚 8 格：窗口顶落在 7 号任务行，0–6 号留在窗口上方；滚轮同时消费
    // pending，之后的窗口位置只由基准决定。
    wheel_down(&mut cx, 8);
    // 锚点跟住同一个任务：关掉 1 号后原 15 号的下标变成 14。
    let anchor = tab_bounds("sidebar-tab-15", &mut cx);
    close_tab(&workspace, 1, &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 9, "closing a background tab keeps the active one");
    assert_eq!(
        tab_bounds("sidebar-tab-14", &mut cx).origin,
        anchor.origin,
        "deleting a row above the window must not shift the visible rows"
    );
}

/// 用户自己折叠当前任务所在组：active 行不在行模型里，reveal 退回钳制，列表
/// 不再每帧被拉到顶部（pending 只由滚轮和 thumb 清除）。
#[gpui::test]
fn collapsing_the_active_tab_group_keeps_the_window_in_place(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = sidebar_with_three_project_groups(cx);
    workspace.update(&mut cx, |workspace, cx| {
        // 行模型 9 行：组头 + 两条任务 ×3。视口 136px：从组头起放得下组头和
        // 一条任务，从任务起放得下两条任务。
        workspace.tabs_viewport_h = 136.0;
        workspace.tabs_scroll = 3; // 窗口 [3, 5)：beta 组头 + beta 的第一条任务
        workspace.active = 2;
        workspace.reveal_active_tab(cx);
        let window_top = |workspace: &NebulaWorkspace, cx: &gpui::App| {
            let rows = workspace.sidebar_list_rows(cx);
            let (heights, _) = workspace.rows_geometry(&rows, cx);
            workspace.rows_window(&rows, &heights).scroll
        };
        assert_eq!(window_top(workspace, cx), 3, "the active task is visible where the user is");
        let beta = workspace.tab_group_info(2, cx).key.clone();
        workspace.sidebar_groups.collapsed.insert(beta, true);
        workspace.reveal_active_tab(cx);
        assert_eq!(
            window_top(workspace, cx),
            3,
            "a user-collapsed group no longer pulls the list to the top"
        );
        assert_eq!(
            workspace.sidebar_groups.collapsed.values().filter(|collapsed| **collapsed).count(),
            1,
            "the group stays collapsed"
        );
    });
}

/// 切换侧栏模式时 `tabs_scroll` 的两种口径（分组 = 行索引、经典 = 任务索引）
/// 各自被 reveal 收敛：切到经典后窗口合法且当前任务可见，切回分组后持久基准
/// 重新等于实际窗口。锁定「口径错位不是可见问题」的结论。
#[gpui::test]
fn switching_sidebar_modes_keeps_the_active_tab_visible(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx, _wheel_down, _viewport_bottom) =
        overflowing_agent_sidebar(cx);
    // 分组模式下切到窗口外的任务：render 把行口径的窗口起点回写成基准。
    workspace.update_in(&mut cx, |workspace, window, cx| workspace.activate_tab(19, window, cx));
    cx.run_until_parked();
    assert_scroll_baseline_synced(&workspace, &mut cx);
    // 切到经典（设置页改开关后热应用里的 reveal）：经典分支即时钳制到任务
    // 口径并写回，当前任务可见。不直接调 `apply_runtime_settings`：它从运行时
    // 设置存储重载全局，空 HOME 下会把被测开关冲回出厂默认。
    cx.update(|_, cx| {
        let mut settings = baseline_settings();
        settings.ai_agent_sidebar = false;
        cx.set_global(settings);
    });
    workspace.update(&mut cx, |workspace, cx| workspace.reveal_active_tab(cx));
    workspace.read_with(&cx, |workspace, cx| {
        let rows = workspace.sidebar_tab_rows(cx);
        let (scroll, show) = workspace.tabs_visible_window(rows.len());
        let slot = rows.reveal_index_of(19).expect("the active tab is listed");
        assert!(
            super::super::tab_scroll::index_visible(slot, scroll, show),
            "the classic window keeps the active tab visible"
        );
    });
    // 切回分组：窗口由 render 重算并回写。
    enable_agent_sidebar(&mut cx);
    workspace.update(&mut cx, |workspace, cx| workspace.reveal_active_tab(cx));
    cx.run_until_parked();
    assert_scroll_baseline_synced(&workspace, &mut cx);
    workspace.read_with(&cx, |workspace, cx| {
        let rows = workspace.sidebar_list_rows(cx);
        let (heights, _) = workspace.rows_geometry(&rows, cx);
        let window = workspace.rows_window(&rows, &heights);
        let active_row = rows
            .iter()
            .position(|row| matches!(row, task_groups::SidebarRow::Tab { ix, .. } if *ix == 19))
            .expect("the active task has a row");
        assert!(
            task_groups::row_index_visible(active_row, window.scroll, window.show),
            "the grouped window keeps the active task visible"
        );
    });
}

/// 删除锚点的换算：被删块（条目，及其组清空时紧邻其上的组头）里位于窗口
/// 顶之上的行数从基准里扣掉；组折叠时条目不在行模型，块以组头结束。
#[gpui::test]
fn removal_anchor_subtracts_only_the_rows_deleted_above_the_window(cx: &mut TestAppContext) {
    let (_directory, workspace, mut cx) = sidebar_with_three_project_groups(cx);
    workspace.update(&mut cx, |workspace, cx| {
        // 行模型 9 行：组头 + 两条任务 ×3（alpha[0,1] beta[2,3] gamma[4,5]）；
        // 视口 66px 每窗一行（条目 64px）。收起 beta：它的任务不占行，被删块
        // 只剩组头。
        workspace.tabs_viewport_h = 66.0;
        workspace.tabs_scroll_pending_reveal = false;
        let beta = workspace.tab_group_info(2, cx).key.clone();
        workspace.sidebar_groups.collapsed.insert(beta, true);
        let remove = |workspace: &mut NebulaWorkspace,
                      cx: &gpui::App,
                      ix: usize,
                      base: usize,
                      expected: usize,
                      why: &str| {
            workspace.tabs_scroll = base;
            let anchor = workspace.anchor_before_removal(ix, cx);
            let _ = workspace.remove_tab_at(ix).expect("tab exists");
            workspace.anchor_after_removal(anchor, cx);
            assert_eq!(workspace.tabs_scroll, expected, "{why}");
        };
        remove(workspace, cx, 2, 5, 5, "a collapsed group that keeps tasks deletes no row");
        // 窗口顶是 gamma 组头，beta 组头在它上一行。
        remove(
            workspace,
            cx,
            2,
            4,
            3,
            "a collapsed group's heading above the window is subtracted",
        );
        remove(workspace, cx, 2, 4, 4, "a row deleted inside the window keeps the baseline");
        // gamma 只剩它（下标 2）：删掉后组头一起消失，两行都在窗口之下。
        remove(workspace, cx, 2, 0, 0, "rows deleted below the window keep the baseline");
        remove(workspace, cx, 0, 2, 1, "a row deleted above the window is subtracted");
        // alpha 只剩它（下标 0）、窗口顶正是它：删掉后组头一起消失，只有组头
        // 在窗口之上。
        remove(workspace, cx, 0, 1, 0, "only the heading above the window is subtracted");
    });
}

/// 换到折叠组里的任务时自动展开它的组（用户 2026-12-09 裁定）：任务行重新
/// 渲染并滚入列表视口；用户自己折叠的其它组保持折叠。
#[gpui::test]
fn activating_a_task_in_a_collapsed_group_expands_it(cx: &mut TestAppContext) {
    let (directory, workspace, mut cx) = sidebar_with_three_project_groups(cx);
    let (beta, gamma) =
        (project_group_key(&directory, "beta"), project_group_key(&directory, "gamma"));
    // 压矮窗口让列表溢出：视口约 200px（组头 + 两个条目）。
    redraw(&mut cx);
    let chrome =
        900.0 - f32::from(workspace.read_with(&cx, |workspace, _| workspace.tabs_viewport_h));
    cx.simulate_resize(gpui::size(px(1280.0), px(chrome + 200.0)));
    cx.run_until_parked();
    workspace.update(&mut cx, |workspace, cx| {
        workspace.toggle_sidebar_group(beta.into(), cx);
        workspace.toggle_sidebar_group(gamma.into(), cx);
    });
    cx.run_until_parked();
    redraw(&mut cx);
    assert!(cx.debug_bounds("sidebar-tab-5").is_none(), "the collapsed group hides its tasks");

    // 通知点击、快捷键等切换入口都走 `activate_tab`：gamma 的 5 号在列表底部。
    workspace.update_in(&mut cx, |workspace, window, cx| workspace.activate_tab(5, window, cx));
    cx.run_until_parked();
    assert_eq!(active_tab(&workspace, &cx), 5);
    let row = tab_bounds("sidebar-tab-5", &mut cx);
    let (top, bottom) = workspace.read_with(&cx, |workspace, _| {
        (workspace.tabs_list_origin.y, workspace.tabs_list_origin.y + px(workspace.tabs_viewport_h))
    });
    assert!(
        row.origin.y >= top && row.bottom() <= bottom + px(0.5),
        "the activated task is revealed inside the list viewport"
    );
    assert!(cx.debug_bounds("sidebar-tab-2").is_none(), "other collapsed groups stay collapsed");

    // 再换到另一个折叠组的任务：同样展开。
    workspace.update_in(&mut cx, |workspace, window, cx| workspace.activate_tab(3, window, cx));
    cx.run_until_parked();
    tab_bounds("sidebar-tab-3", &mut cx);
    assert_eq!(active_tab(&workspace, &cx), 3);
}
