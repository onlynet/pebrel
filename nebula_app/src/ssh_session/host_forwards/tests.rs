use super::*;
use crate::ssh_session::singleflight::PaneLease;

/// 占位转发：不绑监听，只带一条挂起任务（Drop 仍走 abort）。句柄取自一次性
/// current_thread 运行时——运行时随即丢弃，任务被取消，句柄仍可持有与 abort。
fn forward(pool_key: &str, local_port: u16, remote_port: u16) -> LocalForward {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        LocalForward::probe(
            pool_key,
            local_port,
            remote_port,
            tokio::spawn(std::future::pending::<()>()),
        )
    })
}

#[test]
fn forwards_are_listed_per_destination_and_removed_by_local_port() {
    let mut registry = Registry::default();
    assert!(registry.list("a@host").is_empty());
    assert!(!registry.has_forwards("a@host"));
    registry.push("a@host", forward("key-a", 8080, 80));
    registry.push("a@host", forward("key-a", 3001, 3000));
    registry.push("b@host", forward("key-b", 8080, 80));
    assert_eq!(registry.list("a@host"), vec![(8080, 80), (3001, 3000)]);
    assert_eq!(registry.list("b@host"), vec![(8080, 80)]);
    assert!(registry.remove("a@host", 8080));
    assert!(!registry.remove("a@host", 8080), "already stopped");
    assert!(!registry.remove("c@host", 8080), "unknown host");
    assert_eq!(registry.list("a@host"), vec![(3001, 3000)]);
    assert!(registry.remove("a@host", 3001));
    assert!(registry.list("a@host").is_empty());
    assert!(!registry.has_forwards("a@host"), "the host entry leaves with its last forward");
    assert_eq!(registry.list("b@host"), vec![(8080, 80)], "other hosts are untouched");
}

#[test]
fn releasing_a_pool_key_drops_its_forwards_across_destinations_only() {
    let mut registry = Registry::default();
    registry.push("alias@host", forward("pool-1", 8080, 80));
    registry.push("user@host:22", forward("pool-1", 3001, 3000));
    registry.push("other@host", forward("pool-2", 5432, 5432));
    assert_eq!(registry.release_pool_key("pool-1"), 2);
    assert!(registry.list("alias@host").is_empty());
    assert!(registry.list("user@host:22").is_empty());
    assert_eq!(registry.list("other@host"), vec![(5432, 5432)]);
    assert_eq!(registry.release_pool_key("pool-1"), 0, "releasing again is a no-op");
}

#[test]
fn the_last_pane_on_a_connection_releases_its_forwards() {
    // 登记与 pane 计数都是进程级静态表：目的地串与 pool_key 取本测试独有
    // 的值，并行跑的其他测试不会碰到。
    let key = "host-forwards-tests-connection";
    let destination = "lease@localhost";
    push(destination, forward(key, 1080, 3001));
    let first = PaneLease::new(key);
    let second = PaneLease::new(key);
    drop(first);
    assert_eq!(
        list(destination),
        vec![(1080, 3001)],
        "a surviving pane on the connection keeps its forwards"
    );
    drop(second);
    assert!(list(destination).is_empty(), "the last pane leaving stops them");
    assert!(!has_forwards(destination));
}
