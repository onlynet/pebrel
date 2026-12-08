use super::*;

fn header(key: &str, pinned: bool) -> SidebarRow {
    SidebarRow::GroupHeader {
        key: key.into(),
        name: key.into(),
        branch: None,
        tabs: 1,
        collapsed: false,
        pinned,
    }
}

fn tab(ix: usize) -> SidebarRow {
    SidebarRow::Tab { ix }
}

/// 组头 26px、条目 46px（标准密度下的真实档位）。
fn heights_for(rows: &[SidebarRow]) -> Vec<f32> {
    rows.iter().map(|row| if matches!(row, SidebarRow::Tab { .. }) { 46.0 } else { 26.0 }).collect()
}

fn block(scope: &str, key: &str, pinned: bool, top: f32, bottom: f32) -> GroupBlock {
    GroupBlock { scope: scope.into(), key: key.into(), pinned, top, bottom }
}

#[test]
fn blocks_span_from_the_group_header_to_its_last_task_within_their_container() {
    let rows = vec![
        header("A", false),
        tab(0),
        tab(1),
        header("B", true),
        tab(2),
        SidebarRow::SshSectionHeader { count: 1, collapsed: false },
        SidebarRow::HostHeader { key: "ssh:h".into(), name: "h".into(), tabs: 1, collapsed: false },
        header("ssh:h|/srv", false),
        tab(3),
    ];
    let gap = 8.0;
    let blocks = group_blocks(&rows, &heights_for(&rows), gap);
    // 行顶偏移：0, 34, 88, 142, 176, 230, 264, 298, 332。
    assert_eq!(
        blocks,
        vec![
            block(LOCAL_GROUP_SCOPE, "A", false, 0.0, 134.0),
            block(LOCAL_GROUP_SCOPE, "B", true, 142.0, 222.0),
            block("ssh:h", "ssh:h|/srv", false, 298.0, 378.0),
        ]
    );
    // 折叠的组只剩组头一块。
    let mut collapsed = vec![header("A", false)];
    if let SidebarRow::GroupHeader { collapsed, .. } = &mut collapsed[0] {
        *collapsed = true;
    }
    assert_eq!(
        group_blocks(&collapsed, &heights_for(&collapsed), gap),
        vec![block(LOCAL_GROUP_SCOPE, "A", false, 0.0, 26.0)]
    );
}

#[test]
fn drop_targets_are_group_boundaries_and_the_zone_follows_the_group_below_the_line() {
    // 显示顺序 C（置顶，2 任务）、A（2 任务）、B（1 任务）。行顶偏移：
    // 0, 34, 88, 142, 176, 230, 284, 330；块：C 0..134、A 142..276、B 284..376。
    let rows = vec![
        header("C", true),
        tab(0),
        tab(1),
        header("A", false),
        tab(2),
        tab(3),
        header("B", false),
        tab(4),
    ];
    let gap = 8.0;
    let blocks = group_blocks(&rows, &heights_for(&rows), gap);
    let local = SharedString::from(LOCAL_GROUP_SCOPE);
    let drop = |key: &str, y: f32| group_drop(&blocks, &local, &SharedString::from(key), y, gap);

    // 拖 B 指到 C 组内第一条任务上：落点是 C 之前（线正下方是置顶组 C →
    // 置顶区），不是 C 组内某两行之间。
    assert_eq!(
        drop("B", 57.0),
        Some(GroupDrop { insert_at: 0, into_pinned: true, line_content_y: -4.0 })
    );
    // 越过 C 的中点、指到 C 的第二条任务：落点 C 之后、A 之前——线正下方是
    // 未置顶的 A，落在未置顶区。
    assert_eq!(
        drop("B", 111.0),
        Some(GroupDrop { insert_at: 1, into_pinned: false, line_content_y: 138.0 })
    );
    // 指到 A 的第 3 个任务（A 的下半）：落点 A 之后（同层最后一个组，线在
    // A 下沿之后——被拖的 B 自己不算）；指过列表底同样夹到末尾。
    assert_eq!(
        drop("B", 253.0),
        Some(GroupDrop { insert_at: 2, into_pinned: false, line_content_y: 280.0 })
    );
    assert_eq!(drop("B", 5000.0).map(|drop| drop.insert_at), Some(2));
    assert_eq!(drop("B", -5000.0).map(|drop| drop.insert_at), Some(0));
    // 拖置顶的 C 指到 A 组内任务上：线正下方是 A（未置顶）→ 拖出置顶区。
    assert_eq!(drop("C", 150.0).map(|drop| drop.into_pinned), Some(false));
    // 拖 C 指到列表顶：同层其他组只有 A、B，线夹在 A 之前。
    assert_eq!(
        drop("C", 10.0),
        Some(GroupDrop { insert_at: 0, into_pinned: false, line_content_y: 138.0 })
    );
    // 没有同层其他组就没有落点；别的容器的组不算同层。
    let lone = vec![header("X", false), tab(0)];
    let lone_blocks = group_blocks(&lone, &heights_for(&lone), gap);
    assert_eq!(group_drop(&lone_blocks, &local, &SharedString::from("X"), 10.0, gap), None);
    assert_eq!(
        group_drop(
            &blocks,
            &SharedString::from("ssh:elsewhere"),
            &SharedString::from("B"),
            10.0,
            gap
        ),
        None
    );
}
