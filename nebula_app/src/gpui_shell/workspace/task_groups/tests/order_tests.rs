use super::*;

fn keys(names: &[&str]) -> Vec<SharedString> {
    names.iter().map(|name| SharedString::from(*name)).collect()
}

fn local() -> SharedString {
    SharedString::from(LOCAL_GROUP_SCOPE)
}

#[test]
fn pinned_groups_float_up_in_pin_order_and_unpin_returns_to_the_manual_slot() {
    let local = local();
    let mut order = GroupOrder::default();
    let base = keys(&["A", "B", "C"]);
    assert_eq!(order.sort(&local, &base), base, "no user order keeps first-seen order");
    assert!(!order.is_pinned(&local, &base[0]));
    // 先置顶 A 再置顶 B：后点的 B 在上面；toggle 返回新状态。
    assert!(order.toggle_pin(&local, &base[0]));
    assert!(order.toggle_pin(&local, &base[1]));
    assert_eq!(order.sort(&local, &base), keys(&["B", "A", "C"]));
    assert!(order.is_pinned(&local, &base[1]));
    // 取消置顶 B：没拖过 → 回到首见序的原位置。
    assert!(!order.toggle_pin(&local, &base[1]));
    assert_eq!(order.sort(&local, &base), keys(&["A", "B", "C"]));
    assert!(!order.toggle_pin(&local, &base[0]), "A unpinned too before the drag step");
    // 拖过再置顶再取消：回到拖动后的位置，而不是首见序。
    order.drop_group(&local, &base[2], &keys(&["A", "B"]), 0, false);
    assert_eq!(order.sort(&local, &base), keys(&["C", "A", "B"]));
    order.toggle_pin(&local, &base[2]);
    order.toggle_pin(&local, &base[0]);
    assert_eq!(order.sort(&local, &base), keys(&["A", "C", "B"]));
    order.toggle_pin(&local, &base[2]);
    assert_eq!(
        order.sort(&local, &base),
        keys(&["A", "C", "B"]),
        "unpinned C returns to its manual slot ahead of B"
    );
    // 暂时没任务的组还置顶：base 里没有它就不渲染，重新出现时仍在最上。
    assert_eq!(order.sort(&local, &keys(&["B", "C"])), keys(&["C", "B"]));
    assert_eq!(
        order.sort(&local, &keys(&["B", "C", "A"])),
        keys(&["A", "C", "B"]),
        "a pinned group is back on top when it reappears"
    );
}

#[test]
fn dropping_across_the_zone_boundary_switches_the_pin_state() {
    let local = local();
    let base = keys(&["A", "B", "C"]);
    let mut order = GroupOrder::default();
    order.toggle_pin(&local, &base[0]);
    // 未置顶的 B 拖到置顶组 A 之前：变置顶，排到 A 上面。
    order.drop_group(&local, &base[1], &keys(&["A", "C"]), 0, true);
    assert!(order.is_pinned(&local, &base[1]));
    assert_eq!(order.sort(&local, &base), keys(&["B", "A", "C"]));
    // 置顶的 A 拖出置顶区（B 之后、C 之前）：取消置顶，落到未置顶区首位。
    order.drop_group(&local, &base[0], &keys(&["B", "C"]), 1, false);
    assert!(!order.is_pinned(&local, &base[0]));
    assert_eq!(order.sort(&local, &base), keys(&["B", "A", "C"]));
    // 置顶区内重排：B 已置顶，把重新置顶的 A 拖到 B 之前，两个都保持置顶。
    order.toggle_pin(&local, &base[0]);
    assert_eq!(order.sort(&local, &base), keys(&["A", "B", "C"]));
    order.drop_group(&local, &base[1], &keys(&["A", "C"]), 0, true);
    assert_eq!(order.sort(&local, &base), keys(&["B", "A", "C"]));
}

#[test]
fn rewriting_a_container_keeps_groups_that_temporarily_have_no_tasks() {
    let local = local();
    let mut order = GroupOrder::default();
    order.manual.insert(local.clone(), keys(&["Z", "A"]));
    // 新顺序 [C, A, B] 整块落在原 A 的位置：Z（当前没任务）仍在最前。
    order.drop_group(&local, &keys(&["C"])[0], &keys(&["A", "B"]), 0, false);
    assert_eq!(order.manual[&local], keys(&["Z", "C", "A", "B"]));
    assert_eq!(order.sort(&local, &keys(&["A", "B", "C"])), keys(&["C", "A", "B"]));
    // 没拖过的组（D）按首见序排在序列成员之后。
    assert_eq!(order.sort(&local, &keys(&["D", "A", "B", "C"])), keys(&["C", "A", "B", "D"]));
}

#[test]
fn user_order_stays_inside_its_container() {
    let infos = vec![
        info("D:/a"),
        info("D:/b"),
        host_info("build@example.test", "/srv/one"),
        host_info("build@example.test", "/srv/two"),
    ];
    let mut order = GroupOrder::default();
    let host = super::super::task_groups_ssh::host_key("build@example.test");
    assert!(order.toggle_pin(&local(), &SharedString::from("D:/b")));
    assert!(order.toggle_pin(&host, &SharedString::from("ssh:build@example.test|/srv/two")));
    let summarize = |rows: &[SidebarRow]| -> Vec<String> {
        rows.iter()
            .filter_map(|row| match row {
                SidebarRow::GroupHeader { key, pinned, .. } => {
                    Some(format!("{}{key}", if *pinned { "*" } else { "" }))
                },
                SidebarRow::HostHeader { key, .. } => Some(format!("host {key}")),
                SidebarRow::SshSectionHeader { .. } => Some("ssh".into()),
                _ => None,
            })
            .collect()
    };
    // 置顶只在本容器内生效：本地段 b 浮到 a 之前，但浮不到 SSH 段；SSH 子组
    // two 只在自己主机内置顶，不越过主机头。
    assert_eq!(
        summarize(&grouped_rows_with_order(&infos, &HashMap::new(), false, &order)),
        vec![
            "*D:/b".to_owned(),
            "D:/a".into(),
            "ssh".into(),
            "host ssh:build@example.test".into(),
            "*ssh:build@example.test|/srv/two".into(),
            "ssh:build@example.test|/srv/one".into(),
        ]
    );
    // 没有用户顺序的包装保持首见序（既有调用方与测试的口径）。
    assert_eq!(
        summarize(&grouped_rows(&infos, &HashMap::new(), false)),
        vec![
            "D:/a".to_owned(),
            "D:/b".into(),
            "ssh".into(),
            "host ssh:build@example.test".into(),
            "ssh:build@example.test|/srv/one".into(),
            "ssh:build@example.test|/srv/two".into(),
        ]
    );
}
