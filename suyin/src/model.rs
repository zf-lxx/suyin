use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    pub symbol: String,
    pub label: String,
    pub group: String,
    pub unit: String,
    pub last: f64,
    pub prev: Option<f64>,
    pub change_pct: Option<f64>,
    pub change_bp: Option<f64>,
    pub as_of: Option<i64>,
    pub currency: String,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub title: String,
    pub url: String,
    pub summary: String,
    pub published: Option<i64>,
    pub publisher: Option<String>,
    pub source_id: String,
    pub source_title: String,
    pub weight: f32,
    pub hinted_lanes: Vec<String>,
    pub lanes: Vec<String>,
    pub tokens: Vec<String>,
    pub also: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicItem {
    pub id: String,
    pub title: String,
    pub url: String,
    pub summary: String,
    pub published: Option<i64>,
    pub publisher: Option<String>,
    pub source_title: String,
    pub lanes: Vec<String>,
    pub also: Vec<String>,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceStat {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub ok: bool,
    pub items: usize,
    pub quotes: usize,
    pub elapsed_ms: u64,
    pub error: Option<String>,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Premise {
    pub claim: String,
    pub subject: String,
    pub direction: i8,
    pub holds: Option<bool>,
    pub observed: Option<f64>,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverLine {
    pub title: String,
    pub url: String,
    pub source_title: String,
    pub published: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Driver {
    pub lane: String,
    pub label: String,
    pub count: usize,
    pub score: f32,
    pub lines: Vec<DriverLine>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Brief {
    pub lead: String,
    pub read: String,
    pub regime_id: String,
    pub regime_title: String,
    pub premises: Vec<Premise>,
    pub drivers: Vec<Driver>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    pub parallelism: usize,
    pub per_host: usize,
    pub sources: usize,
    pub elapsed_ms: u64,
    pub plugin_kinds: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerStats {
    pub added: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub version: String,
    pub generated_at: i64,
    pub query: String,
    pub engine: EngineInfo,
    pub quotes: Vec<Quote>,
    pub brief: Brief,
    pub items: Vec<PublicItem>,
    pub sources: Vec<SourceStat>,
    pub ledger: LedgerStats,
}

#[derive(Debug, Clone)]
pub struct Batch {
    pub items: Vec<Item>,
    pub quotes: Vec<Quote>,
    pub warning: Option<String>,
}

impl Batch {
    pub fn empty() -> Self {
        Self {
            items: Vec::new(),
            quotes: Vec::new(),
            warning: None,
        }
    }
}
