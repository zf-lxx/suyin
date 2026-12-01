use serde::Deserialize;

fn default_true() -> bool {
    true
}
fn default_limit() -> usize {
    15
}
fn default_weight() -> f32 {
    1.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct FileConfig {
    pub parallel: Option<usize>,
    pub per_host: Option<usize>,
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub source: Vec<SourceCfg>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SourceCfg {
    pub kind: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub hl: String,
    #[serde(default)]
    pub gl: String,
    #[serde(default)]
    pub ceid: String,
    #[serde(default = "default_limit")]
    pub limit: usize,
    #[serde(default = "default_weight")]
    pub weight: f32,
    #[serde(default)]
    pub lanes: Vec<String>,
    #[serde(default)]
    pub symbols: Vec<String>,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl FileConfig {
    pub fn from_str(text: &str) -> Result<Self, String> {
        let cfg: Self = toml::from_str(text).map_err(|err| format!("配置解析失败: {err}"))?;
        let mut seen = std::collections::HashSet::new();
        for source in cfg.source.iter().filter(|s| s.enabled) {
            if source.id.trim().is_empty() {
                return Err("插件 id 不能为空".into());
            }
            if !seen.insert(source.id.clone()) {
                return Err(format!("插件 id 重复: {}", source.id));
            }
        }
        Ok(cfg)
    }
}
