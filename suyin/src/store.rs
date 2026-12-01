use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use crate::model::PublicItem;

pub struct Ledger {
    path: std::path::PathBuf,
    seen: HashSet<String>,
    total: usize,
}

impl Ledger {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|err| format!("无法创建沉淀目录: {err}"))?;
            }
        }
        let mut seen = HashSet::new();
        let mut total = 0usize;
        if path.exists() {
            let file = File::open(path).map_err(|err| format!("无法读取沉淀: {err}"))?;
            for line in BufReader::new(file).lines() {
                let line = line.map_err(|err| format!("沉淀读取中断: {err}"))?;
                if line.trim().is_empty() {
                    continue;
                }
                total += 1;
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) {
                    if let Some(id) = value.get("id").and_then(|item| item.as_str()) {
                        seen.insert(id.to_string());
                    }
                }
            }
        }
        Ok(Self {
            path: path.to_path_buf(),
            seen,
            total,
        })
    }

    pub fn append(&mut self, items: &[PublicItem], now: i64) -> Result<usize, String> {
        let mut added = 0usize;
        let mut buffer = String::new();
        for item in items {
            if item.id.is_empty() || !self.seen.insert(item.id.clone()) {
                continue;
            }
            let record = serde_json::json!({
                "id": item.id,
                "title": item.title,
                "url": item.url,
                "published": item.published,
                "sourceTitle": item.source_title,
                "lanes": item.lanes,
                "firstSeen": now,
            });
            buffer.push_str(&record.to_string());
            buffer.push('\n');
            added += 1;
        }
        if added > 0 {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)
                .map_err(|err| format!("无法写入沉淀: {err}"))?;
            file.write_all(buffer.as_bytes())
                .map_err(|err| format!("沉淀写入失败: {err}"))?;
        }
        self.total += added;
        Ok(added)
    }

    pub fn total(&self) -> usize {
        self.total
    }
}
