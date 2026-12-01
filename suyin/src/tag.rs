use crate::util::is_cjk;

struct Lane {
    id: &'static str,
    words: &'static [&'static str],
}

const LANES: &[Lane] = &[
    Lane {
        id: "oil",
        words: &[
            "原油", "油价", "石油", "布伦特", "布油", "减产", "crude", "brent", "wti", "opec",
            "barrel", "oil price", "oil prices", "oil jumps", "oil rises", "oil falls",
        ],
    },
    Lane {
        id: "geo",
        words: &[
            "霍尔木兹", "胡塞", "袭击", "油轮", "中东", "伊朗", "以色列", "俄乌", "战争", "红海",
            "hormuz", "houthi", "missile", "tanker", "strait", "iran", "israel", "gaza", "ukraine",
            "middle east",
        ],
    },
    Lane {
        id: "rates",
        words: &[
            "美联储", "降息", "加息", "收益率", "美债", "通胀", "非农", "鲍威尔", "federal reserve",
            "powell", "treasury", "yield", "yields", "rate hike", "rate cut", "inflation", "cpi",
            "payroll", "jobs report", "fomc",
        ],
    },
    Lane {
        id: "tech",
        words: &[
            "纳斯达克", "纳指", "英伟达", "芯片", "科技股", "半导体", "人工智能", "nasdaq", "nvidia",
            "semiconductor", "openai", "anthropic", "tech stock", "tech stocks", "chipmaker",
            "artificial intelligence",
        ],
    },
    Lane {
        id: "fx",
        words: &["美元指数", "美元", "dollar index", "dxy", "greenback"],
    },
    Lane {
        id: "crypto",
        words: &["比特币", "bitcoin", "btc", "crypto"],
    },
    Lane {
        id: "equity",
        words: &["美股", "股市", "标普", "s&p", "wall street"],
    },
];

pub fn lanes_for(title: &str, summary: &str, hinted: &[String]) -> Vec<String> {
    let mut text = String::with_capacity(title.len() + summary.len() + 1);
    text.push_str(title);
    text.push(' ');
    text.push_str(summary);
    let lower = text.to_lowercase();
    let mut found = Vec::new();
    if gold_market(&lower) {
        found.push("gold".into());
    }
    for lane in LANES {
        if lane.words.iter().any(|word| hit(&lower, word)) {
            found.push(lane.id.to_string());
        }
    }
    if found.is_empty() {
        if hinted.is_empty() {
            found.push("other".into());
        } else {
            found.extend(hinted.iter().cloned());
        }
    }
    found
}

fn gold_market(text: &str) -> bool {
    const SPECIFIC: &[&str] = &[
        "金价", "黄金价", "黄金期货", "现货金", "沪金", "伦敦金", "金市", "bullion", "xau",
        "spot gold", "gold price", "gold prices", "gold futures",
    ];
    if SPECIFIC.iter().any(|word| hit(text, word)) {
        return true;
    }
    let cues = [
        "涨", "跌", "价", "盎司", "美元", "期货", "收盘", "走高", "走低", "ounce", "price", "prices",
        "futures", "falls", "rises", "jumps", "drops", "slips", "gains", "rally", "record",
    ];
    if text.contains("黄金") && cues.iter().any(|cue| text.contains(cue)) {
        let equity = ["股息", "股价", "黄金股", "市值", "财报", "市盈"]
            .iter()
            .any(|word| text.contains(word));
        let metal = ["金价", "现货", "期货", "盎司", "伦敦金", "沪金", "金市"]
            .iter()
            .any(|word| text.contains(word));
        if !(equity && !metal) {
            return true;
        }
    }
    if hit(text, "gold") && cues.iter().any(|cue| hit(text, cue) || text.contains(cue)) {
        return true;
    }
    false
}

pub fn lane_label(id: &str) -> &'static str {
    match id {
        "oil" => "原油与供给",
        "geo" => "地缘与航运",
        "rates" => "利率与美联储",
        "tech" => "科技与芯片",
        "gold" => "黄金",
        "fx" => "美元",
        "crypto" => "加密资产",
        "equity" => "股市",
        _ => "其他",
    }
}

pub fn hit(text_lower: &str, keyword: &str) -> bool {
    let keyword = keyword.to_lowercase();
    if keyword.chars().any(is_cjk) {
        return text_lower.contains(&keyword);
    }
    let bytes = text_lower.as_bytes();
    let needle = keyword.as_bytes();
    if needle.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(rel) = text_lower[start..].find(&keyword) {
        let index = start + rel;
        let before_ok = index == 0 || !bytes[index - 1].is_ascii_alphanumeric();
        let after = index + needle.len();
        let after_ok = after >= bytes.len() || !bytes[after].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        start = index + 1;
        if start >= text_lower.len() {
            break;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_supply_shock_without_bare_oil_false_friends() {
        let lanes = lanes_for(
            "Brent jumps after tanker attacks near Hormuz",
            "crude supply",
            &[],
        );
        assert!(lanes.iter().any(|lane| lane == "oil"));
        assert!(lanes.iter().any(|lane| lane == "geo"));
        assert!(!lanes_for("foil packaging weekly", "", &[]).iter().any(|l| l == "oil"));
        assert!(!lanes_for("河南郑州：银杏落叶铺就“黄金步道”", "", &[])
            .iter()
            .any(|lane| lane == "gold"));
        assert!(lanes_for("现货黄金下跌，金价失守", "", &[])
            .iter()
            .any(|lane| lane == "gold"));
        assert!(!lanes_for("老铺黄金把自己跌成了高息股", "股息率上升", &[])
            .iter()
            .any(|lane| lane == "gold"));
    }
}
