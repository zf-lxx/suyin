use std::fs;
use std::sync::Arc;
use std::time::Instant;

use tokio::time::{timeout, Duration};

use crate::brief;
use crate::config::FileConfig;
use crate::context::Context;
use crate::model::{EngineInfo, Item, LedgerStats, Quote, Report, SourceStat};
use crate::plugins::{self, Source};
use crate::store::Ledger;
use crate::util::clean_query;

pub struct RunOpts {
    pub config_path: String,
    pub query: String,
    pub ledger_path: String,
}

pub async fn run(opts: RunOpts) -> Result<Report, String> {
    let started = Instant::now();
    let text = fs::read_to_string(&opts.config_path)
        .map_err(|err| format!("读不到配置 {}: {err}", opts.config_path))?;
    let config = FileConfig::from_str(&text)?;
    let parallel = config.parallel.unwrap_or(12).clamp(1, 32);
    let per_host = config.per_host.unwrap_or(4).clamp(1, 8);
    let timeout_secs = config.timeout_secs.unwrap_or(30).clamp(8, 60);
    let query = {
        let cleaned = clean_query(&opts.query);
        if cleaned.is_empty() {
            "油价 黄金 科技股 美债 发生了什么".to_string()
        } else {
            cleaned
        }
    };
    let now = chrono::Utc::now().timestamp();
    let ctx = Context::new(query.clone(), now, parallel, per_host)?;

    let mut sources: Vec<Arc<dyn Source>> = Vec::new();
    for cfg in config.source.iter().filter(|source| source.enabled) {
        sources.push(plugins::build(cfg)?);
    }
    sources.push(plugins::dynamic_news("q-en", "问句 · 英文", &query, false));
    sources.push(plugins::dynamic_news("q-zh", "问句 · 中文", &query, true));

    let mut tasks = Vec::new();
    for (index, source) in sources.iter().cloned().enumerate() {
        let ctx = ctx.clone();
        tasks.push(async move {
            let began = Instant::now();
            let result = timeout(Duration::from_secs(timeout_secs), source.collect(&ctx)).await;
            let elapsed = began.elapsed().as_millis() as u64;
            (index, source, result, elapsed)
        });
    }
    let mut finished = Vec::new();
    let mut set = tokio::task::JoinSet::new();
    for task in tasks {
        set.spawn(task);
    }
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(row) => finished.push(row),
            Err(err) => return Err(format!("采集任务中断: {err}")),
        }
    }
    finished.sort_by_key(|(index, _, _, _)| *index);

    let mut items: Vec<Item> = Vec::new();
    let mut quotes: Vec<Quote> = Vec::new();
    let mut stats = Vec::new();
    for (_, source, result, elapsed_ms) in finished {
        let stat = match result {
            Ok(Ok(batch)) => {
                let items_n = batch.items.len();
                let quotes_n = batch.quotes.len();
                items.extend(batch.items);
                quotes.extend(batch.quotes);
                SourceStat {
                    id: source.id().to_string(),
                    title: source.title().to_string(),
                    kind: source.kind().to_string(),
                    ok: true,
                    items: items_n,
                    quotes: quotes_n,
                    elapsed_ms,
                    error: None,
                    warning: batch.warning,
                }
            }
            Ok(Err(err)) => SourceStat {
                id: source.id().to_string(),
                title: source.title().to_string(),
                kind: source.kind().to_string(),
                ok: false,
                items: 0,
                quotes: 0,
                elapsed_ms,
                error: Some(clip(&err)),
                warning: None,
            },
            Err(_) => SourceStat {
                id: source.id().to_string(),
                title: source.title().to_string(),
                kind: source.kind().to_string(),
                ok: false,
                items: 0,
                quotes: 0,
                elapsed_ms,
                error: Some("超时".into()),
                warning: None,
            },
        };
        stats.push(stat);
    }

    let failed = stats.iter().filter(|stat| !stat.ok).count();
    let (mut brief, all_items) = brief::prepare(items, &quotes, &query, now);
    if failed > 0 {
        brief.caveats.push(format!("这次有 {failed} 个插件没有返回。"));
    }
    let mut ledger = Ledger::open(std::path::Path::new(&opts.ledger_path))?;
    let added = ledger.append(&all_items, now)?;
    let total = ledger.total();
    let mut report_items = all_items;
    report_items.truncate(60);

    Ok(Report {
        version: env!("CARGO_PKG_VERSION").into(),
        generated_at: now,
        query,
        engine: EngineInfo {
            parallelism: parallel,
            per_host,
            sources: stats.len(),
            elapsed_ms: started.elapsed().as_millis() as u64,
            plugin_kinds: plugins::kinds().iter().map(|kind| (*kind).to_string()).collect(),
        },
        quotes,
        brief,
        items: report_items,
        sources: stats,
        ledger: LedgerStats { added, total },
    })
}

fn clip(text: &str) -> String {
    text.chars().take(180).collect()
}
