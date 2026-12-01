use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::Value;
use tokio::process::Command;

use crate::config::SourceCfg;
use crate::context::Context;
use crate::model::{Batch, Item, Quote};
use crate::rss::{self, RawEntry};
use crate::util::{form_encode, path_encode, round_digits};

#[async_trait]
pub trait Source: Send + Sync {
    fn id(&self) -> &str;
    fn title(&self) -> &str;
    fn kind(&self) -> &str;
    async fn collect(&self, ctx: &Context) -> Result<Batch, String>;
}

pub fn build(cfg: &SourceCfg) -> Result<Arc<dyn Source>, String> {
    match cfg.kind.as_str() {
        "rss" => Ok(Arc::new(RssSource::from_cfg(cfg)?)),
        "google_news" => Ok(Arc::new(GoogleNews::from_cfg(cfg)?)),
        "yahoo_quotes" => Ok(Arc::new(YahooQuotes::from_cfg(cfg)?)),
        "hn" => Ok(Arc::new(HackerNews::from_cfg(cfg)?)),
        "exec" => Ok(Arc::new(ExecSource::from_cfg(cfg)?)),
        other => Err(format!(
            "未知插件类型 {other}。已有 rss、google_news、yahoo_quotes、hn、exec"
        )),
    }
}

pub fn kinds() -> &'static [&'static str] {
    &["rss", "google_news", "yahoo_quotes", "hn", "exec"]
}

pub fn dynamic_news(id: &str, title: &str, query: &str, chinese: bool) -> Arc<dyn Source> {
    let (hl, gl, ceid) = if chinese {
        ("zh-CN", "CN", "CN:zh-Hans")
    } else {
        ("en-US", "US", "US:en")
    };
    Arc::new(GoogleNews {
        id: id.to_string(),
        title: title.to_string(),
        query: format!("{query} when:2d"),
        hl: hl.into(),
        gl: gl.into(),
        ceid: ceid.into(),
        limit: 16,
        weight: 1.35,
        lanes: Vec::new(),
    })
}

fn news_item(entry: RawEntry, source_id: &str, source_title: &str, weight: f32, lanes: &[String]) -> Item {
    Item {
        title: entry.title,
        url: entry.url,
        summary: entry.summary,
        published: entry.published,
        publisher: entry.publisher,
        source_id: source_id.to_string(),
        source_title: source_title.to_string(),
        weight,
        hinted_lanes: lanes.to_vec(),
        lanes: Vec::new(),
        tokens: Vec::new(),
        also: Vec::new(),
    }
}

struct RssSource {
    id: String,
    title: String,
    url: String,
    limit: usize,
    weight: f32,
    lanes: Vec<String>,
}

impl RssSource {
    fn from_cfg(cfg: &SourceCfg) -> Result<Self, String> {
        if !cfg.url.starts_with("http") {
            return Err(format!("{} 缺少 url", cfg.id));
        }
        Ok(Self {
            id: cfg.id.clone(),
            title: cfg.title.clone(),
            url: cfg.url.clone(),
            limit: cfg.limit.clamp(1, 40),
            weight: cfg.weight,
            lanes: cfg.lanes.clone(),
        })
    }
}

#[async_trait]
impl Source for RssSource {
    fn id(&self) -> &str { &self.id }
    fn title(&self) -> &str { &self.title }
    fn kind(&self) -> &str { "rss" }

    async fn collect(&self, ctx: &Context) -> Result<Batch, String> {
        let fetch = ctx.get_text(&self.url).await?;
        let entries = rss::parse_feed(&fetch.body, self.limit)?;
        let items = entries
            .into_iter()
            .map(|entry| news_item(entry, &self.id, &self.title, self.weight, &self.lanes))
            .collect();
        Ok(Batch { items, quotes: Vec::new(), warning: None })
    }
}

struct GoogleNews {
    id: String,
    title: String,
    query: String,
    hl: String,
    gl: String,
    ceid: String,
    limit: usize,
    weight: f32,
    lanes: Vec<String>,
}

impl GoogleNews {
    fn from_cfg(cfg: &SourceCfg) -> Result<Self, String> {
        if cfg.query.trim().is_empty() {
            return Err(format!("{} 缺少 query", cfg.id));
        }
        Ok(Self {
            id: cfg.id.clone(),
            title: cfg.title.clone(),
            query: cfg.query.clone(),
            hl: if cfg.hl.is_empty() { "en-US".into() } else { cfg.hl.clone() },
            gl: if cfg.gl.is_empty() { "US".into() } else { cfg.gl.clone() },
            ceid: if cfg.ceid.is_empty() { "US:en".into() } else { cfg.ceid.clone() },
            limit: cfg.limit.clamp(1, 30),
            weight: cfg.weight,
            lanes: cfg.lanes.clone(),
        })
    }
}

#[async_trait]
impl Source for GoogleNews {
    fn id(&self) -> &str { &self.id }
    fn title(&self) -> &str { &self.title }
    fn kind(&self) -> &str { "google_news" }

    async fn collect(&self, ctx: &Context) -> Result<Batch, String> {
        let url = format!(
            "https://news.google.com/rss/search?q={}&hl={}&gl={}&ceid={}",
            form_encode(&self.query),
            form_encode(&self.hl),
            form_encode(&self.gl),
            form_encode(&self.ceid),
        );
        let fetch = ctx.get_text(&url).await?;
        let entries = rss::parse_feed(&fetch.body, self.limit)?;
        let items = entries
            .into_iter()
            .map(|entry| news_item(entry, &self.id, &self.title, self.weight, &self.lanes))
            .collect();
        Ok(Batch { items, quotes: Vec::new(), warning: None })
    }
}

struct SymbolSpec {
    symbol: String,
    label: String,
    group: String,
    unit: String,
}

struct YahooQuotes {
    id: String,
    title: String,
    symbols: Vec<SymbolSpec>,
}

impl YahooQuotes {
    fn from_cfg(cfg: &SourceCfg) -> Result<Self, String> {
        if cfg.symbols.is_empty() {
            return Err(format!("{} 缺少 symbols", cfg.id));
        }
        let mut symbols = Vec::new();
        for raw in &cfg.symbols {
            let parts: Vec<&str> = raw.split('|').collect();
            if parts.len() < 3 {
                return Err(format!("{} 的代码格式应为 SYMBOL|名称|分组|单位", cfg.id));
            }
            symbols.push(SymbolSpec {
                symbol: parts[0].trim().to_string(),
                label: parts[1].trim().to_string(),
                group: parts[2].trim().to_string(),
                unit: parts.get(3).copied().unwrap_or("price").trim().to_string(),
            });
        }
        Ok(Self {
            id: cfg.id.clone(),
            title: cfg.title.clone(),
            symbols,
        })
    }
}

#[async_trait]
impl Source for YahooQuotes {
    fn id(&self) -> &str { &self.id }
    fn title(&self) -> &str { &self.title }
    fn kind(&self) -> &str { "yahoo_quotes" }

    async fn collect(&self, ctx: &Context) -> Result<Batch, String> {
        let mut joins = tokio::task::JoinSet::new();
        for (index, spec) in self.symbols.iter().enumerate() {
            let ctx = ctx.clone();
            let symbol = spec.symbol.clone();
            let label = spec.label.clone();
            let group = spec.group.clone();
            let unit = spec.unit.clone();
            joins.spawn(async move {
                let result = fetch_quote(&ctx, &symbol, &label, &group, &unit).await;
                (index, symbol, result)
            });
        }
        let mut done = Vec::new();
        while let Some(joined) = joins.join_next().await {
            if let Ok(row) = joined {
                done.push(row);
            }
        }
        done.sort_by_key(|(index, _, _)| *index);
        let mut quotes = Vec::new();
        let mut failed = Vec::new();
        for (_, symbol, result) in done {
            match result {
                Ok(quote) => quotes.push(quote),
                Err(err) => failed.push(format!("{symbol}: {err}")),
            }
        }
        if quotes.is_empty() {
            return Err(format!("行情全部失败（{}）", failed.join("；")));
        }
        let warning = if failed.is_empty() {
            None
        } else {
            Some(format!("部分代码失败：{}", failed.join("；")))
        };
        Ok(Batch { items: Vec::new(), quotes, warning })
    }
}

async fn fetch_quote(
    ctx: &Context,
    symbol: &str,
    label: &str,
    group: &str,
    unit: &str,
) -> Result<Quote, String> {
    let url = format!(
        "https://query1.finance.yahoo.com/v8/finance/chart/{}?interval=1d&range=10d",
        path_encode(symbol)
    );
    let fetch = ctx.get_text(&url).await?;
    let value: Value = serde_json::from_str(&fetch.body).map_err(|err| format!("JSON 无效: {err}"))?;
    parse_yahoo(&value, symbol, label, group, unit)
}

pub fn parse_yahoo(value: &Value, symbol: &str, label: &str, group: &str, unit: &str) -> Result<Quote, String> {
    let result = value
        .pointer("/chart/result/0")
        .ok_or_else(|| {
            value
                .pointer("/chart/error/description")
                .and_then(|item| item.as_str())
                .unwrap_or("无行情")
                .to_string()
        })?;
    let meta = &result["meta"];
    let last = meta["regularMarketPrice"]
        .as_f64()
        .ok_or_else(|| "缺少最新价".to_string())?;
    let closes: Vec<f64> = result
        .pointer("/indicators/quote/0/close")
        .and_then(|node| node.as_array())
        .map(|rows| rows.iter().filter_map(|row| row.as_f64()).collect())
        .unwrap_or_default();
    let prev = if closes.len() >= 2 {
        let last_close = *closes.last().unwrap();
        let prior = closes[closes.len() - 2];
        if last.abs() > f64::EPSILON && ((last_close - last).abs() / last.abs()) < 0.003 {
            Some(prior)
        } else {
            Some(last_close)
        }
    } else {
        None
    };
    let change_pct = prev
        .filter(|prior| prior.abs() > f64::EPSILON)
        .map(|prior| round_digits((last - prior) / prior * 100.0, 2))
        .or_else(|| meta["regularMarketChangePercent"].as_f64().map(|pct| round_digits(pct, 2)));
    let change_bp = if unit == "yield" {
        prev.map(|prior| round_digits((last - prior) * 100.0, 1))
    } else {
        None
    };
    Ok(Quote {
        symbol: symbol.to_string(),
        label: label.to_string(),
        group: group.to_string(),
        unit: unit.to_string(),
        last: round_digits(last, 4),
        prev: prev.map(|prior| round_digits(prior, 4)),
        change_pct,
        change_bp,
        as_of: meta["regularMarketTime"].as_i64(),
        currency: meta["currency"].as_str().unwrap_or("").to_string(),
    })
}

struct HackerNews {
    id: String,
    title: String,
    query: String,
    limit: usize,
    weight: f32,
    lanes: Vec<String>,
}

impl HackerNews {
    fn from_cfg(cfg: &SourceCfg) -> Result<Self, String> {
        if cfg.query.trim().is_empty() {
            return Err(format!("{} 缺少 query", cfg.id));
        }
        Ok(Self {
            id: cfg.id.clone(),
            title: cfg.title.clone(),
            query: cfg.query.clone(),
            limit: cfg.limit.clamp(1, 20),
            weight: cfg.weight,
            lanes: cfg.lanes.clone(),
        })
    }
}

#[async_trait]
impl Source for HackerNews {
    fn id(&self) -> &str { &self.id }
    fn title(&self) -> &str { &self.title }
    fn kind(&self) -> &str { "hn" }

    async fn collect(&self, ctx: &Context) -> Result<Batch, String> {
        let url = format!(
            "https://hn.algolia.com/api/v1/search_by_date?query={}&tags=story&hitsPerPage={}",
            form_encode(&self.query),
            self.limit
        );
        let fetch = ctx.get_text(&url).await?;
        let value: Value = serde_json::from_str(&fetch.body).map_err(|err| format!("JSON 无效: {err}"))?;
        let hits = value["hits"].as_array().cloned().unwrap_or_default();
        let mut items = Vec::new();
        for hit in hits.into_iter().take(self.limit) {
            let title = hit["title"].as_str().unwrap_or("").trim().to_string();
            if title.is_empty() {
                continue;
            }
            let url = hit["url"]
                .as_str()
                .filter(|url| url.starts_with("http"))
                .map(|url| url.to_string())
                .or_else(|| {
                    hit["objectID"]
                        .as_str()
                        .map(|id| format!("https://news.ycombinator.com/item?id={id}"))
                });
            let Some(url) = url else { continue };
            let published = hit["created_at"].as_str().and_then(parse_rfc3339);
            items.push(Item {
                title,
                url,
                summary: String::new(),
                published,
                publisher: Some("Hacker News".into()),
                source_id: self.id.clone(),
                source_title: self.title.clone(),
                weight: self.weight,
                hinted_lanes: self.lanes.clone(),
                lanes: Vec::new(),
                tokens: Vec::new(),
                also: Vec::new(),
            });
        }
        Ok(Batch { items, quotes: Vec::new(), warning: None })
    }
}

fn parse_rfc3339(value: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|dt| dt.timestamp())
}

struct ExecSource {
    id: String,
    title: String,
    command: String,
    args: Vec<String>,
    weight: f32,
    lanes: Vec<String>,
}

impl ExecSource {
    fn from_cfg(cfg: &SourceCfg) -> Result<Self, String> {
        if cfg.command.trim().is_empty() {
            return Err(format!("{} 缺少 command", cfg.id));
        }
        if cfg.command.contains('\n') || cfg.args.iter().any(|arg| arg.contains('\0')) {
            return Err("命令参数无效".into());
        }
        Ok(Self {
            id: cfg.id.clone(),
            title: cfg.title.clone(),
            command: cfg.command.clone(),
            args: cfg.args.clone(),
            weight: cfg.weight,
            lanes: cfg.lanes.clone(),
        })
    }
}

#[async_trait]
impl Source for ExecSource {
    fn id(&self) -> &str { &self.id }
    fn title(&self) -> &str { &self.title }
    fn kind(&self) -> &str { "exec" }

    async fn collect(&self, ctx: &Context) -> Result<Batch, String> {
        let mut command = Command::new(&self.command);
        command
            .args(&self.args)
            .env("SUYIN_QUERY", ctx.query())
            .kill_on_drop(true)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let output = tokio::time::timeout(Duration::from_secs(12), command.output())
            .await
            .map_err(|_| "外部插件超时".to_string())?
            .map_err(|err| format!("外部插件无法启动: {err}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("外部插件退出 {}: {}", output.status, stderr.chars().take(180).collect::<String>()));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let value: Value = serde_json::from_str(stdout.trim()).map_err(|err| format!("外部插件 JSON 无效: {err}"))?;
        let rows = value.as_array().ok_or("外部插件需要输出 JSON 数组")?;
        let mut items = Vec::new();
        for row in rows.iter().take(30) {
            let title = row["title"].as_str().unwrap_or("").trim().to_string();
            let url = row["url"].as_str().unwrap_or("").trim().to_string();
            if title.is_empty() || !url.starts_with("http") {
                continue;
            }
            items.push(Item {
                title,
                url,
                summary: row["summary"].as_str().unwrap_or("").chars().take(240).collect(),
                published: row["published"].as_i64(),
                publisher: row["publisher"].as_str().map(|s| s.to_string()),
                source_id: self.id.clone(),
                source_title: self.title.clone(),
                weight: self.weight,
                hinted_lanes: self.lanes.clone(),
                lanes: Vec::new(),
                tokens: Vec::new(),
                also: Vec::new(),
            });
        }
        Ok(Batch { items, quotes: Vec::new(), warning: None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn yahoo_day_change_uses_prior_close() {
        let value = json!({
            "chart": {
                "result": [{
                    "meta": {
                        "currency": "USD",
                        "regularMarketPrice": 86.5,
                        "regularMarketTime": 1796138056
                    },
                    "indicators": { "quote": [{ "close": [82.4, 86.5] }] }
                }]
            }
        });
        let quote = parse_yahoo(&value, "CL=F", "WTI 原油", "oil", "price").unwrap();
        assert!((quote.change_pct.unwrap() - 4.98).abs() < 0.05, "{}", quote.change_pct.unwrap());
        let value = json!({
            "chart": {
                "result": [{
                    "meta": { "regularMarketPrice": 5.032, "currency": "USD" },
                    "indicators": { "quote": [{ "close": [4.90, 5.032] }] }
                }]
            }
        });
        let quote = parse_yahoo(&value, "^TNX", "美债10Y", "rates", "yield").unwrap();
        assert!((quote.change_bp.unwrap() - 13.2).abs() < 0.2);
    }
}
