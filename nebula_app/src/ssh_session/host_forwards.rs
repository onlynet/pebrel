//! 主机级本地端口转发登记（fork 增量；决策与被否定方案见
//! `architecture/notes/nebula_app/ssh_session/2026-12-08-host-scoped-local-forwarding.md`）。
//!
//! 转发归主机连接所有，不归创建它的 pane：同一 SSH 目的地（弹窗副标题那串）
//! 的全部 pane——跨窗口也算——在弹窗里看到同一份列表，都能添加与停止。
//! 生命周期挂在连接池的使用计数上：每条转发记下建立时命中的 pool_key，
//! 最后一个使用该连接的 pane 离开（[`super::singleflight::PaneLease`] 计数
//! 归零，即连接池条目被驱逐的同一时刻）时一并回收——连接没了，监听留着
//! 也只会逐连接失败。
//!
//! 进程级登记、不依赖 `cx`：回收点在连接层（`PaneLease::drop`，可能在
//! tokio 工作线程上），与 `singleflight` 的 pane 计数同一形态的 `OnceLock`
//! 静态表。

use std::collections::HashMap;
use std::sync::{Mutex as StdMutex, OnceLock};

use super::LocalForward;

/// 目的地 → 该主机现有的转发；最后一条转发离开即删表项。
#[derive(Default)]
struct Registry {
    hosts: HashMap<String, Vec<LocalForward>>,
}

impl Registry {
    fn list(&self, destination: &str) -> Vec<(u16, u16)> {
        self.hosts
            .get(destination)
            .map(|forwards| {
                forwards
                    .iter()
                    .map(|forward| (forward.local_port(), forward.remote_port()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn push(&mut self, destination: &str, forward: LocalForward) {
        self.hosts.entry(destination.to_owned()).or_default().push(forward);
    }

    /// 按本地端口停一条；停掉最后一条时表项一并删除。
    fn remove(&mut self, destination: &str, local_port: u16) -> bool {
        let Some(forwards) = self.hosts.get_mut(destination) else {
            return false;
        };
        let Some(position) = forwards.iter().position(|forward| forward.local_port() == local_port)
        else {
            return false;
        };
        forwards.remove(position);
        if forwards.is_empty() {
            self.hosts.remove(destination);
        }
        true
    }

    fn has_forwards(&self, destination: &str) -> bool {
        self.hosts.contains_key(destination)
    }

    /// 这条连接的最后一个使用者离开：回收它建立的全部转发（同一连接可能
    /// 以不同目的地串开过转发），返回回收条数。
    fn release_pool_key(&mut self, pool_key: &str) -> usize {
        let mut released = 0;
        for forwards in self.hosts.values_mut() {
            forwards.retain(|forward| {
                if forward.pool_key() == pool_key {
                    released += 1;
                    false
                } else {
                    true
                }
            });
        }
        self.hosts.retain(|_, forwards| !forwards.is_empty());
        released
    }
}

fn registry() -> &'static StdMutex<Registry> {
    static REGISTRY: OnceLock<StdMutex<Registry>> = OnceLock::new();
    REGISTRY.get_or_init(|| StdMutex::new(Registry::default()))
}

fn with<T>(update: impl FnOnce(&mut Registry) -> T) -> T {
    let mut registry = registry().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    update(&mut registry)
}

/// 某主机现有的转发（本地端口, 服务器端口），按建立顺序。
pub(crate) fn list(destination: &str) -> Vec<(u16, u16)> {
    with(|registry| registry.list(destination))
}

/// 转发落地：建立成功后归入主机登记。
pub(crate) fn push(destination: &str, forward: LocalForward) {
    with(|registry| registry.push(destination, forward));
}

/// 停止某主机上本地端口为 `local_port` 的转发；返回是否真停了一条。
pub(crate) fn remove(destination: &str, local_port: u16) -> bool {
    with(|registry| registry.remove(destination, local_port))
}

pub(crate) fn has_forwards(destination: &str) -> bool {
    with(|registry| registry.has_forwards(destination))
}

/// 由 `PaneLease::drop` 在连接使用者计数归零时调用。
pub(super) fn release_pool_key(pool_key: &str) -> usize {
    with(|registry| registry.release_pool_key(pool_key))
}

#[cfg(test)]
mod tests;
