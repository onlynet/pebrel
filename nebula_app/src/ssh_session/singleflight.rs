//! 连接池的 single-flight 与自愈（fork 增量；上游建连逻辑零改动）。
//!
//! A：per-pool-key 建连互斥——并发首连在锁上排队，胜者认证入池后，等待
//!    者经上游 `authenticated_route` / `connect_shell` 开头的池前检查自然
//!    复用（v2.6.6 起 `connect_shell` 绕过 `authenticated_route`，门卫挂在
//!    它外层）；
//! S1：后台 exec 通道打开失败即摘除池条目，池在下一次用户建连时自愈；
//! S3：池条目驱逐感知存活 pane 计数，最后一个使用者离开才驱逐。

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex as StdMutex, OnceLock};

use nebula_terminal::event::WindowSize;

use super::{
    AcquiredSession, NoopSshEventHost, ResolvedRoute, SessionError, SharedSession, SshDestination,
    SshEventHost, lifecycle::ShellChannel, resume::ResumeTarget,
};

fn establishment_registry() -> &'static StdMutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>> {
    static REGISTRY: OnceLock<StdMutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
        OnceLock::new();
    REGISTRY.get_or_init(|| StdMutex::new(HashMap::new()))
}

fn acquire_establishment(key: &str) -> Arc<tokio::sync::Mutex<()>> {
    let mut registry =
        establishment_registry().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    registry.entry(key.to_owned()).or_default().clone()
}

/// 调用方持锁期间注册表只挂自身一份 Arc；strong_count 回到 1 即摘键。
/// 被取消的等待者不经过这里（其 permit Arc 随 future drop），条目留待下
/// 一次 acquire/release 收敛——注册表上限为不同 pool_key 数，有界。
fn release_establishment(key: &str) {
    let mut registry =
        establishment_registry().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if registry.get(key).is_some_and(|lock| Arc::strong_count(lock) == 1) {
        registry.remove(key);
    }
}

async fn serialized<T>(key: &str, inner: impl Future<Output = T>) -> T {
    let permit = acquire_establishment(key);
    let guard = permit.lock().await;
    let result = inner.await;
    drop(guard);
    drop(permit);
    release_establishment(key);
    result
}

/// 并发首连的 single-flight 门卫：同 pool_key 的建连互斥排队。上游
/// `authenticated_route` 开头即查池，等待者拿到锁后自动命中胜者刚插入的
/// 池条目，因此上游函数体保持零改动。`unattended`（设置页连接测试）维
/// 持上游语义直通，不参与排队。
pub(super) async fn authenticated_route_serialized<H: SshEventHost>(
    route: &ResolvedRoute,
    progress: Option<&H>,
    unattended: bool,
    allow_host_key_prompt: bool,
) -> Result<AcquiredSession, SessionError> {
    if unattended {
        return super::authenticated_route(route, progress, unattended, allow_host_key_prompt)
            .await;
    }
    let key = route.pool_key();
    serialized(&key, super::authenticated_route(route, progress, unattended, allow_host_key_prompt))
        .await
}

/// 上游 v2.6.6 的 `lifecycle::connect_shell` 绕过了 `authenticated_route`：
/// 池未命中直接 `fresh_route`，且要到 shell 通道开成之后才发布进池。单飞
/// 门卫因此挂在它外层——池未命中时同 pool_key 的并发首连整体排队，等待者
/// 进门即命中胜者已发布的池条目（只锁 `fresh_route` 会留出「认证完成到
/// 发布」的空窗，等待者会在空窗里再认证一次）；池已命中的后续 pane 不排队。
pub(super) async fn connect_shell_serialized<H: SshEventHost>(
    route: &ResolvedRoute,
    size: WindowSize,
    remote_cwd: Option<&str>,
    target: Option<&ResumeTarget>,
    progress: &H,
) -> Result<(AcquiredSession, ShellChannel, String), SessionError> {
    let key = route.pool_key();
    if super::pool::cached(&key).await.is_some() {
        return super::lifecycle::connect_shell(route, size, remote_cwd, target, progress).await;
    }
    serialized(&key, super::lifecycle::connect_shell(route, size, remote_cwd, target, progress))
        .await
}

fn pane_counts() -> &'static StdMutex<HashMap<String, u64>> {
    static COUNTS: OnceLock<StdMutex<HashMap<String, u64>>> = OnceLock::new();
    COUNTS.get_or_init(|| StdMutex::new(HashMap::new()))
}

/// 一个 pane 对某 pool_key 连接的使用权。Drop 释放计数——`lifecycle::run`
/// 的任何提前返回（如首次开 shell 失败的 `return Err`）也不会泄漏。计数
/// 归零即这条连接再无使用者：其上的主机级端口转发一并回收（`host_forwards`）。
pub(super) struct PaneLease {
    key: String,
}

impl PaneLease {
    pub(super) fn new(key: &str) -> Self {
        let mut counts = pane_counts().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *counts.entry(key.to_owned()).or_insert(0) += 1;
        Self { key: key.to_owned() }
    }

    fn users(&self) -> u64 {
        pane_counts()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&self.key)
            .copied()
            .unwrap_or(0)
    }

    /// 计数含自身；`users() <= 1` 即本 pane 是该连接的最后一个使用者。
    pub(super) fn is_last_pane(&self) -> bool {
        self.users() <= 1
    }

    /// 上游清理分支（lifecycle.rs）的守卫版驱逐：仅当本 pane 是最后使用
    /// 者才驱逐。共享会话被其他 pane 正常使用时，单个 pane 的通道错误不
    /// 再把池条目误摘。
    pub(super) async fn evict_if_last(&self, session: &SharedSession) {
        if self.is_last_pane() {
            super::evict_pooled_session(&self.key, session).await;
        }
    }
}

impl Drop for PaneLease {
    fn drop(&mut self) {
        let last_user = {
            let mut counts = pane_counts().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            match counts.get_mut(&self.key) {
                Some(count) if *count > 1 => {
                    *count -= 1;
                    false
                },
                Some(_) => {
                    counts.remove(&self.key);
                    true
                },
                None => false,
            }
        };
        // 连接的最后一个使用者离开：先放开计数锁再回收转发（回收会 abort
        // 监听任务，不与计数表互相持锁）。
        if last_user {
            super::host_forwards::release_pool_key(&self.key);
        }
    }
}

/// 后台 exec 的通道获取：解析地址 → 取（或按需建立）已认证连接 → 开独立
/// exec 通道。与上游 `open_exec_channel` 的唯一差别在最后一步：开通道失
/// 败立即摘除这条池连接——坏/满（如服务端 MaxSessions 打满）的连接不再
/// 发给后续消费者，池在下一次用户驱动的建连时自愈。不主动重连：后台路
/// 径重建连等于无凭据新连接，只会把密码框随机弹给用户。
pub(super) async fn open_exec_channel_recovered(
    raw_destination: &str,
) -> Result<russh::Channel<russh::client::Msg>, SessionError> {
    let profiles_path = crate::display::nebula_data_dir().join("ssh_profiles.json");
    let raw = raw_destination.to_owned();
    let (destination, profile) = tokio::task::spawn_blocking(move || {
        let destination = SshDestination::resolve(&raw)?;
        let profiles = crate::ssh_profiles::SshProfiles::load(&profiles_path)
            .unwrap_or_else(|_| crate::ssh_profiles::SshProfiles::default());
        Ok::<_, std::io::Error>((destination, profiles.for_destination(&raw)))
    })
    .await
    .map_err(|err| format!("SSH 地址解析任务失败: {err}"))??;

    let route = super::resolve_connection_route(&destination, &profile, 0, None).await?;
    let acquired =
        authenticated_route_serialized(&route, None::<&NoopSshEventHost>, false, true).await?;
    match super::lifecycle::network("exec channel", acquired.session.channel_open_session()).await {
        Ok(channel) => Ok(channel),
        Err(error) => {
            super::evict_pooled_session(&acquired.key, &acquired.session).await;
            Err(error)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// 与 lifecycle/tests.rs 同款：单线程 runtime + 10s 超时兜底（死锁转失败）。
    fn check(future: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(
            async {
                tokio::time::timeout(std::time::Duration::from_secs(10), future)
                    .await
                    .expect("singleflight 测试超时（疑似死锁）");
            },
        );
    }

    fn establishment_registry_has(key: &str) -> bool {
        establishment_registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains_key(key)
    }

    fn pane_users(key: &str) -> u64 {
        pane_counts()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(key)
            .copied()
            .unwrap_or(0)
    }

    #[test]
    fn pane_lease_counts_users_and_releases_on_drop() {
        assert_eq!(pane_users("lease-key"), 0);
        let first = PaneLease::new("lease-key");
        assert_eq!(pane_users("lease-key"), 1);
        let second = PaneLease::new("lease-key");
        assert_eq!(pane_users("lease-key"), 2);
        assert!(!first.is_last_pane());
        assert!(!second.is_last_pane());
        drop(second);
        assert!(first.is_last_pane());
        drop(first);
        assert_eq!(pane_users("lease-key"), 0);
    }

    #[test]
    fn same_key_establishment_runs_exclusively() {
        let first_done = Arc::new(AtomicBool::new(false));
        let observed = Arc::new(AtomicBool::new(false));
        check(async {
            let a = serialized("exclusive", async {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                first_done.store(true, Ordering::SeqCst);
            });
            let observed = observed.clone();
            let first_done = first_done.clone();
            let b = serialized("exclusive", async move {
                observed.store(first_done.load(Ordering::SeqCst), Ordering::SeqCst);
            });
            let ((), ()) = tokio::join!(a, b);
        });
        // b 进入即证明 a 已完成（join 语义）；若锁失效，b 会先进入且观察到 false。
        assert!(observed.load(Ordering::SeqCst), "第二个建连必须在第一个完成后才进入");
    }

    #[test]
    fn different_keys_establish_concurrently() {
        let inside = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let gate = (Arc::new(tokio::sync::Notify::new()), Arc::new(tokio::sync::Notify::new()));
        check(async {
            let a = {
                let (flag, gate) = (inside.0.clone(), gate.0.clone());
                serialized("concurrent-a", async move {
                    flag.store(true, Ordering::SeqCst);
                    gate.notified().await;
                })
            };
            let b = {
                let (flag, gate) = (inside.1.clone(), gate.1.clone());
                serialized("concurrent-b", async move {
                    flag.store(true, Ordering::SeqCst);
                    gate.notified().await;
                })
            };
            let coordinator = async {
                while !(inside.0.load(Ordering::SeqCst) && inside.1.load(Ordering::SeqCst)) {
                    tokio::task::yield_now().await;
                }
                gate.0.notify_one();
                gate.1.notify_one();
            };
            tokio::join!(a, b, coordinator);
        });
    }

    #[test]
    fn dropped_waiter_leaves_registry_clean() {
        check(async {
            let (entered_tx, entered_rx) = tokio::sync::oneshot::channel::<()>();
            let (release_tx, release_rx) = tokio::sync::oneshot::channel::<()>();
            // 持有者：拿到锁后发信号、挂起，直至收到释放信号——期间一直持锁。
            let mut holder = Box::pin(serialized("cancel", async move {
                entered_tx.send(()).expect("进入信号通道存活");
                release_rx.await.expect("释放信号通道存活");
            }));
            tokio::select! {
                _ = holder.as_mut() => panic!("持有者不应在释放信号前完成"),
                entered = entered_rx => entered.expect("进入信号通道存活"),
            }
            // 等待者：持有者持锁期间构造并轮询，只能停在锁上；随后被取消。
            let mut waiter = Box::pin(serialized("cancel", async {}));
            tokio::select! {
                _ = waiter.as_mut() => panic!("等待者不应在持有者持锁期间完成"),
                _ = tokio::time::sleep(std::time::Duration::from_millis(10)) => {},
            }
            drop(waiter);
            release_tx.send(()).expect("释放信号通道存活");
            holder.await;
            // 取消过等待者之后，新调用必须仍可进入，且注册表正常收敛。
            serialized("cancel", async {}).await;
        });
        assert!(!establishment_registry_has("cancel"));
    }
}
