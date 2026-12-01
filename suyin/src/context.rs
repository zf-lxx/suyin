use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::util::host_of;

pub struct Context {
    inner: Arc<Inner>,
}

struct Inner {
    query: String,
    now: i64,
    http: reqwest::Client,
    global: Arc<Semaphore>,
    hosts: Mutex<HashMap<String, Arc<Semaphore>>>,
    per_host: usize,
}

pub struct Fetch {
    pub status: u16,
    pub body: String,
    pub final_url: String,
}

impl Context {
    pub fn new(query: String, now: i64, parallel: usize, per_host: usize) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            )
            .timeout(Duration::from_secs(8))
            .connect_timeout(Duration::from_secs(4))
            .pool_max_idle_per_host(4)
            .redirect(reqwest::redirect::Policy::limited(4))
            .gzip(true)
            .brotli(true)
            .build()
            .map_err(|err| format!("HTTP 客户端初始化失败: {err}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                query,
                now,
                http,
                global: Arc::new(Semaphore::new(parallel.max(1))),
                hosts: Mutex::new(HashMap::new()),
                per_host: per_host.max(1),
            }),
        })
    }

    pub fn query(&self) -> &str {
        &self.inner.query
    }

    pub fn now(&self) -> i64 {
        self.inner.now
    }

    pub async fn get_text(&self, url: &str) -> Result<Fetch, String> {
        let host = host_of(url);
        let host_sem = {
            let mut guard = self
                .inner
                .hosts
                .lock()
                .map_err(|_| "并发闸门锁损坏".to_string())?;
            guard
                .entry(host)
                .or_insert_with(|| Arc::new(Semaphore::new(self.inner.per_host)))
                .clone()
        };
        // Host permit first, then the global one. Never hold the global permit
        // while waiting on a host, or two gates can deadlock.
        let _host_permit: OwnedSemaphorePermit = host_sem
            .acquire_owned()
            .await
            .map_err(|_| "并发闸门已关闭".to_string())?;
        let _global_permit: OwnedSemaphorePermit = self
            .inner
            .global
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| "并发闸门已关闭".to_string())?;

        let mut last_status = 0u16;
        for attempt in 0..2 {
            let response = self
                .inner
                .http
                .get(url)
                .header(
                    "Accept",
                    "application/rss+xml, application/atom+xml, application/xml, application/json;q=0.9, text/xml;q=0.8, */*;q=0.7",
                )
                .header("Accept-Language", "zh-CN,zh;q=0.9,en;q=0.8")
                .send()
                .await
                .map_err(|err| format!("请求失败: {err}"))?;
            let status = response.status().as_u16();
            let final_url = response.url().to_string();
            if response.status().is_success() {
                let bytes = response
                    .bytes()
                    .await
                    .map_err(|err| format!("读取响应失败: {err}"))?;
                if bytes.len() > 1_800_000 {
                    return Err("响应超过 1.8MB，已丢弃".into());
                }
                let body = String::from_utf8_lossy(&bytes)
                    .trim_start_matches('\u{feff}')
                    .to_string();
                return Ok(Fetch {
                    status,
                    body,
                    final_url,
                });
            }
            last_status = status;
            let retry = attempt == 0 && (status == 429 || response.status().is_server_error());
            if retry {
                tokio::time::sleep(Duration::from_millis(280)).await;
                continue;
            }
            return Err(format!("HTTP {status}"));
        }
        Err(format!("HTTP {last_status}"))
    }
}

impl Clone for Context {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}
