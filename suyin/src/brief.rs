use crate::model::{Brief, Driver, DriverLine, Item, Premise, PublicItem, Quote};
use crate::tag::{hit, lane_label};
use crate::util::{fnv1a64, jaccard, normalize_title, round_digits, title_tokens};

#[derive(Clone, Copy, Debug)]
struct Moves {
    oil: Option<f64>,
    gold: Option<f64>,
    tech: Option<f64>,
    rates_bp: Option<f64>,
    fx: Option<f64>,
}

struct Ranked {
    item: Item,
    score: f32,
    id: String,
}

pub fn prepare<'a>(
    items: Vec<Item>,
    quotes: &'a [Quote],
    query: &str,
    now: i64,
) -> (Brief, Vec<PublicItem>) {
    let moves = moves_from(quotes);
    let topics = topics_of(query);
    let mut ranked = Vec::with_capacity(items.len());
    for mut item in items {
        item.lanes = crate::tag::lanes_for(&item.title, &item.summary, &item.hinted_lanes);
        item.tokens = title_tokens(&item.title);
        let id = format!("{:016x}", fnv1a64(normalize_title(&item.title).as_bytes()));
        let score = score_of(&item, now, &topics);
        ranked.push(Ranked { item, score, id });
    }
    ranked.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    let folded = fold(ranked);
    let brief = build_brief(&folded, quotes, &moves, query, now);
    let public_items = folded
        .iter()
        .map(|row| PublicItem {
            id: row.id.clone(),
            title: row.item.title.clone(),
            url: row.item.url.clone(),
            summary: row.item.summary.clone(),
            published: row.item.published,
            publisher: row.item.publisher.clone(),
            source_title: row.item.source_title.clone(),
            lanes: row.item.lanes.clone(),
            also: row.item.also.clone(),
            score: round_digits(f64::from(row.score), 3) as f32,
        })
        .collect();
    (brief, public_items)
}

fn fold(mut rows: Vec<Ranked>) -> Vec<Ranked> {
    let mut kept: Vec<Ranked> = Vec::new();
    for row in rows.drain(..) {
        if let Some(index) = kept.iter().position(|existing| same_story(existing, &row)) {
            let existing = &mut kept[index];
            if !existing.item.also.contains(&row.item.source_title)
                && existing.item.source_title != row.item.source_title
                && existing.item.also.len() < 4
            {
                existing.item.also.push(row.item.source_title.clone());
            }
            if row.item.weight > existing.item.weight {
                let also = std::mem::take(&mut existing.item.also);
                let previous = existing.item.source_title.clone();
                *existing = row;
                existing.item.also = also;
                if !existing.item.also.contains(&previous) && existing.item.source_title != previous {
                    existing.item.also.push(previous);
                }
                existing
                    .item
                    .also
                    .retain(|name| name != &existing.item.source_title);
            }
        } else {
            kept.push(row);
        }
    }
    kept.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    kept
}

fn same_story(left: &Ranked, right: &Ranked) -> bool {
    if left.id == right.id {
        return true;
    }
    jaccard(&left.item.tokens, &right.item.tokens) >= 0.72
}

fn score_of(item: &Item, now: i64, topics: &[String]) -> f32 {
    let age_h = match item.published {
        Some(ts) => ((now - ts).max(0) as f32) / 3600.0,
        None => 36.0,
    };
    let recency = (-age_h / 30.0).exp();
    let mut score = item.weight * recency;
    if item.lanes.iter().any(|lane| topics.iter().any(|topic| topic == lane)) {
        score *= 1.75;
    }
    if age_h > 120.0 {
        score *= 0.25;
    }
    score
}

fn topics_of(query: &str) -> Vec<String> {
    let mut topics = Vec::new();
    let lower = query.to_lowercase();
    let pairs = [
        ("oil", &["油价", "原油", "石油", "布伦特", "oil", "crude", "brent", "wti"][..]),
        ("gold", &["黄金", "金价", "gold", "bullion"][..]),
        ("tech", &["科技股", "科技", "纳指", "纳斯达克", "芯片", "英伟达", "nasdaq", "nvidia", "tech"][..]),
        ("rates", &["收益率", "美债", "美联储", "利率", "通胀", "yield", "treasury", "fed"][..]),
        ("fx", &["美元", "dollar", "dxy"][..]),
        ("crypto", &["比特币", "bitcoin", "btc"][..]),
        ("geo", &["中东", "霍尔木兹", "袭击", "hormuz", "war"][..]),
    ];
    for (topic, words) in pairs {
        if words.iter().any(|word| hit(&lower, word)) {
            topics.push(topic.to_string());
        }
    }
    topics
}

fn moves_from(quotes: &[Quote]) -> Moves {
    Moves {
        oil: leg(quotes, &["CL=F", "BZ=F"], "oil", false),
        gold: leg(quotes, &["GC=F"], "gold", false),
        tech: leg(quotes, &["^IXIC", "NQ=F"], "tech", false),
        fx: leg(quotes, &["DX-Y.NYB"], "fx", false),
        rates_bp: leg(quotes, &["^TNX"], "rates", true),
    }
}

fn leg(quotes: &[Quote], prefer: &[&str], group: &str, bp: bool) -> Option<f64> {
    for symbol in prefer {
        if let Some(quote) = quotes.iter().find(|quote| quote.symbol == *symbol) {
            let value = if bp { quote.change_bp } else { quote.change_pct };
            if value.is_some() {
                return value;
            }
        }
    }
    avg(quotes, group, bp)
}

fn avg(quotes: &[Quote], group: &str, bp: bool) -> Option<f64> {
    let values: Vec<f64> = quotes
        .iter()
        .filter(|quote| quote.group == group)
        .filter_map(|quote| if bp { quote.change_bp } else { quote.change_pct })
        .collect();
    if values.is_empty() {
        None
    } else {
        Some(values.iter().sum::<f64>() / values.len() as f64)
    }
}

fn build_brief(rows: &[Ranked], quotes: &[Quote], moves: &Moves, query: &str, now: i64) -> Brief {
    let premises = premises_of(query, moves);
    let (regime_id, regime_title, regime_body) = regime(moves);
    let drivers = drivers_of(rows);
    let mut caveats = vec![
        "这是规则和关键词归纳，用来对照价格和标题，不是因果鉴定，也不是投资建议。".into(),
        "行情取自 Yahoo Finance 日线，标题来自各插件源，会有延迟、转载和口径差。".into(),
    ];
    if quotes.is_empty() {
        caveats.insert(0, "这次没有拿到行情，不能核对问句里的涨跌。".into());
    }
    polarity_caveat(rows, moves, &mut caveats);
    side_moves(quotes, &mut caveats);
    if let Some(newest) = rows.iter().filter_map(|row| row.item.published).max() {
        if now - newest > 36 * 3600 {
            caveats.push("最新标题也已经超过 36 小时，价格可能已经走到标题前面。".into());
        }
    }

    let tape = tape_sentence(quotes);
    let premise_note = if premises.iter().any(|premise| premise.holds == Some(false)) {
        "问句里有的前提和此刻盘面不符，下面按实际价格解释，不按问句解释。"
    } else if premises.iter().any(|premise| premise.holds.is_none()) {
        "有的前提在日度波动里还看不出来。"
    } else if premises.is_empty() {
        ""
    } else {
        "问句里的方向和盘面一致，可以沿这个方向看标题。"
    };
    let top = drivers.first().map(|driver| {
        format!(
            "标题密度最高的是「{}」，{} 条。",
            driver.label, driver.count
        )
    });
    let mut read = String::new();
    if !regime_body.is_empty() {
        read.push_str(regime_body);
        read.push_str(" ");
    }
    if let Some(top) = top {
        read.push_str(&top);
        read.push(' ');
    }
    if !premise_note.is_empty() {
        read.push_str(premise_note);
    }

    let lead = if tape.is_empty() {
        "行情暂缺。下面只按标题聚类，方向未核对。".into()
    } else {
        format!("{tape} {regime_title}。")
    };

    Brief {
        lead,
        read: read.trim().to_string(),
        regime_id: regime_id.into(),
        regime_title: regime_title.into(),
        premises,
        drivers,
        caveats,
    }
}

fn drivers_of(rows: &[Ranked]) -> Vec<Driver> {
    let mut lanes: Vec<&str> = Vec::new();
    for row in rows {
        for lane in &row.item.lanes {
            if !lanes.iter().any(|known| *known == lane) {
                lanes.push(lane.as_str());
            }
        }
    }
    let mut drivers = Vec::new();
    for lane in lanes {
        if lane == "other" {
            continue;
        }
        let matching: Vec<&Ranked> = rows
            .iter()
            .filter(|row| row.item.lanes.iter().any(|item_lane| item_lane == lane))
            .collect();
        if matching.is_empty() {
            continue;
        }
        let score = matching.iter().map(|row| row.score).sum::<f32>();
        let lines = matching
            .iter()
            .take(3)
            .map(|row| DriverLine {
                title: row.item.title.clone(),
                url: row.item.url.clone(),
                source_title: row
                    .item
                    .publisher
                    .clone()
                    .unwrap_or_else(|| row.item.source_title.clone()),
                published: row.item.published,
            })
            .collect();
        drivers.push(Driver {
            lane: lane.to_string(),
            label: lane_label(lane).to_string(),
            count: matching.len(),
            score: round_digits(f64::from(score), 2) as f32,
            lines,
        });
    }
    drivers.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    drivers.truncate(4);
    drivers
}

fn regime(moves: &Moves) -> (&'static str, &'static str, &'static str) {
    let oil = moves.oil;
    let gold = moves.gold;
    let tech = moves.tech;
    let bp = moves.rates_bp;
    if oil.is_none() && gold.is_none() && tech.is_none() && bp.is_none() {
        return (
            "no_tape",
            "没有行情对照",
            "没有价格就无法判断问句里的涨跌是否发生。标题只能说明人们在讨论什么。",
        );
    }
    let oil_v = oil.unwrap_or(0.0);
    let gold_v = gold.unwrap_or(0.0);
    let tech_v = tech.unwrap_or(0.0);
    let bp_v = bp.unwrap_or(0.0);
    if oil.is_some()
        && oil_v > 0.8
        && tech.is_some()
        && tech_v < -0.4
        && gold.is_some()
        && gold_v < -0.15
        && bp.is_some()
        && bp_v > 1.5
    {
        return (
            "supply_and_duration",
            "供给冲击叠久期压缩",
            "油价上冲、收益率抬升，黄金和科技一起走弱。这组价格通常是供给扰动推高通胀预期，名义利率上升后，长久期的科技股和黄金被同一只手折现。标题若集中在海峡、油轮、产油国，供给是起点；若集中在美联储和就业，利率在放大跌幅。",
        );
    }
    if oil.is_some() && oil_v > 0.8 && tech.is_some() && tech_v < -0.4 && gold.is_some() && gold_v > 0.4
    {
        return (
            "geopolitical_risk_off",
            "地缘风险溢价",
            "原油涨、股市跌、黄金涨，更像风险溢价而不是单纯的加息交易：供应担忧推油，避险资金买黄金，风险资产承压。要看标题是不是落在袭击、航运和产油区。",
        );
    }
    if oil.is_some() && oil_v > 0.8 && bp.is_some() && bp_v > 2.0 && tech.unwrap_or(0.0) > -0.3 {
        return (
            "inflation_with_bid",
            "再通胀，风险资产还没塌",
            "原油和美债收益率一起上行，股市没有同步下跌。市场在交易供给或再通胀，风险偏好还在。黄金偏弱说明实际利率或美元在加压；黄金偏强则更接近避险，而不是单纯的持有成本。",
        );
    }
    if bp.is_some() && bp_v > 4.0 && tech.is_some() && tech_v < -0.5 && gold.unwrap_or(0.0) < 0.2 {
        return (
            "rates_shock",
            "利率冲击",
            "收益率跳升是主线，科技承压，黄金也不强。这更像金融条件收紧，不是油价单独驱动。标题应优先看美联储、通胀和就业。",
        );
    }
    if tech.is_some() && tech_v < -1.0 && oil.unwrap_or(0.0).abs() < 0.6 && gold.unwrap_or(0.0) > 0.3 {
        return (
            "growth_scare",
            "成长股风险偏好退潮",
            "科技股明显走弱，原油安静，黄金偏强。更像增长或估值退潮，而不是通胀冲击。",
        );
    }
    let quiet = oil.unwrap_or(0.0).abs() < 0.4
        && gold.unwrap_or(0.0).abs() < 0.4
        && tech.unwrap_or(0.0).abs() < 0.4
        && bp.unwrap_or(0.0).abs() < 2.0
        && moves.fx.unwrap_or(0.0).abs() < 0.25;
    if quiet && oil.is_some() && tech.is_some() {
        return (
            "quiet",
            "日度波动很轻",
            "这几条主线今天的价格波动都不大。标题可能在讲预期、会议，或更早的一段回撤，价格本身还没有跟上那个故事。",
        );
    }
    (
        "mixed",
        "几条腿方向不一致",
        "价格没有落进单一模板。把标题按主题拆开看，避免把同时发生说成因果关系。黄金用来区分避险和实际利率，收益率用来区分是不是金融条件在收紧。",
    )
}

fn tape_sentence(quotes: &[Quote]) -> String {
    let mut parts = Vec::new();
    for (symbol, fallback_group) in [
        ("CL=F", "oil"),
        ("GC=F", "gold"),
        ("^IXIC", "tech"),
        ("^TNX", "rates"),
        ("DX-Y.NYB", "fx"),
    ] {
        let quote = quotes
            .iter()
            .find(|quote| quote.symbol == symbol)
            .or_else(|| quotes.iter().find(|quote| quote.group == fallback_group));
        let Some(quote) = quote else { continue };
        if quote.group == "rates" {
            if let Some(bp) = quote.change_bp {
                parts.push(format!("{} {} {:+.0}bp", quote.label, fmt_level(quote), bp));
            }
        } else if let Some(pct) = quote.change_pct {
            parts.push(format!("{} {} {:+.1}%", quote.label, fmt_level(quote), pct));
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("较前一交易日，{}。", parts.join("，"))
    }
}

fn fmt_level(quote: &Quote) -> String {
    if quote.unit == "yield" {
        format!("{:.2}%", quote.last)
    } else if quote.last >= 1000.0 {
        format!("{:.0}", quote.last)
    } else {
        format!("{:.2}", quote.last)
    }
}

fn premises_of(query: &str, moves: &Moves) -> Vec<Premise> {
    let mut out = Vec::new();
    for clause in query.split(|ch| "，。,.、;；\n".contains(ch)) {
        let clause = clause.trim();
        if clause.is_empty() {
            continue;
        }
        let Some(direction) = direction_of(clause) else {
            continue;
        };
        for &(subject, words) in subjects() {
            let lower = clause.to_lowercase();
            if !words.iter().any(|word| hit(&lower, word)) {
                continue;
            }
            if out.iter().any(|premise: &Premise| premise.subject == subject) {
                continue;
            }
            let (observed, unit, holds) = observe(subject, direction, moves);
            out.push(Premise {
                claim: format!(
                    "{}{}",
                    subject_name(subject),
                    if direction > 0 { "上涨" } else { "下跌" }
                ),
                subject: subject.into(),
                direction,
                holds,
                observed,
                unit: unit.into(),
            });
        }
    }
    out
}

fn subjects() -> &'static [(&'static str, &'static [&'static str])] {
    &[
        ("oil", &["油价", "原油", "石油", "布伦特", "oil", "crude", "brent", "wti"]),
        ("gold", &["黄金", "金价", "gold", "bullion"]),
        ("tech", &["科技股", "科技", "纳指", "纳斯达克", "芯片", "英伟达", "nasdaq", "nvidia", "tech"]),
        ("rates", &["收益率", "美债", "利率", "yield", "treasury"]),
        ("fx", &["美元", "dollar"]),
    ]
}

fn subject_name(subject: &str) -> &'static str {
    match subject {
        "oil" => "油价",
        "gold" => "黄金",
        "tech" => "科技股",
        "rates" => "美债收益率",
        "fx" => "美元",
        _ => "该资产",
    }
}

fn direction_of(clause: &str) -> Option<i8> {
    let lower = clause.to_lowercase();
    let up = ["暴涨", "大涨", "飙升", "上涨", "走高", "攀升", "surge", "soar", "rally", "jump", "rises", "rise", "涨"]
        .iter()
        .any(|word| hit(&lower, word));
    let down = ["暴跌", "大跌", "下挫", "下跌", "走低", "decline", "slump", "drop", "falls", "fall", "跌"]
        .iter()
        .any(|word| hit(&lower, word));
    match (up, down) {
        (true, false) => Some(1),
        (false, true) => Some(-1),
        _ => None,
    }
}

fn observe(subject: &str, direction: i8, moves: &Moves) -> (Option<f64>, &'static str, Option<bool>) {
    let (value, threshold, unit) = match subject {
        "oil" => (moves.oil, 0.45, "pct"),
        "gold" => (moves.gold, 0.35, "pct"),
        "tech" => (moves.tech, 0.35, "pct"),
        "fx" => (moves.fx, 0.25, "pct"),
        "rates" => (moves.rates_bp, 2.0, "bp"),
        _ => (None, 1.0, "pct"),
    };
    let Some(value) = value else {
        return (None, unit, None);
    };
    if value.abs() < threshold {
        return (Some(round_digits(value, 2)), unit, None);
    }
    let sign: i8 = if value > 0.0 { 1 } else { -1 };
    (Some(round_digits(value, 2)), unit, Some(sign == direction))
}

fn polarity_caveat(rows: &[Ranked], moves: &Moves, caveats: &mut Vec<String>) {
    let checks = [
        ("oil", moves.oil, 0.8),
        ("gold", moves.gold, 0.6),
        ("tech", moves.tech, 0.6),
    ];
    for (lane, change, thresh) in checks {
        let Some(change) = change else { continue };
        if change.abs() < thresh {
            continue;
        }
        let mut up = 0;
        let mut down = 0;
        for row in rows.iter().filter(|row| row.item.lanes.iter().any(|item| item == lane)).take(8) {
            let text = row.item.title.to_lowercase();
            if ["surge", "jump", "gain", "rise", "rally", "higher", "涨", "升"].iter().any(|w| hit(&text, w)) {
                up += 1;
            }
            if ["fall", "drop", "sink", "slump", "decline", "lower", "跌", "降"].iter().any(|w| hit(&text, w)) {
                down += 1;
            }
        }
        if change > 0.0 && down > up + 1 {
            caveats.push(format!(
                "「{}」的报价在涨，但相关标题里下跌措辞更多，可能在讲另一个时段。",
                lane_label(lane)
            ));
        }
        if change < 0.0 && up > down + 1 {
            caveats.push(format!(
                "「{}」的报价在跌，但相关标题里上涨措辞更多，可能在讲反弹或另一市场。",
                lane_label(lane)
            ));
        }
    }
}

fn side_moves(quotes: &[Quote], caveats: &mut Vec<String>) {
    let oils: Vec<&Quote> = quotes
        .iter()
        .filter(|quote| quote.group == "oil" && quote.change_pct.is_some())
        .collect();
    if oils.len() >= 2 {
        let left = oils[0].change_pct.unwrap_or(0.0);
        let right = oils[1].change_pct.unwrap_or(0.0);
        if left.signum() != right.signum() && left.abs() > 1.0 && right.abs() > 1.0 {
            caveats.push(format!(
                "{} {:+.1}%，{} {:+.1}%。两个原油报价方向相反，涨跌前提按 {} 核对。",
                oils[0].label, left, oils[1].label, right, oils[0].label
            ));
        }
    }
    if let Some(silver) = quotes.iter().find(|quote| quote.symbol == "SI=F") {
        if let Some(pct) = silver.change_pct {
            if pct.abs() > 2.5 {
                caveats.push(format!(
                    "白银较前一交易日 {pct:+.1}%。它的工业属性强时，会和黄金分开走。"
                ));
            }
        }
    }
    if let Some(btc) = quotes.iter().find(|quote| quote.symbol == "BTC-USD") {
        if let Some(pct) = btc.change_pct {
            if pct.abs() > 4.0 {
                caveats.push(format!("比特币较前一交易日 {pct:+.1}%，风险偏好的旁证，不拿来解释油价。"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quote(symbol: &str, group: &str, unit: &str, last: f64, prev: f64) -> Quote {
        let change_pct = (last - prev) / prev * 100.0;
        let change_bp = if unit == "yield" { Some((last - prev) * 100.0) } else { None };
        Quote {
            symbol: symbol.into(),
            label: symbol.into(),
            group: group.into(),
            unit: unit.into(),
            last,
            prev: Some(prev),
            change_pct: Some(change_pct),
            change_bp,
            as_of: None,
            currency: "USD".into(),
        }
    }

    fn item(title: &str, lane: &str) -> Item {
        Item {
            title: title.into(),
            url: format!("https://example.com/{title}"),
            summary: String::new(),
            published: Some(1_700_000_000),
            publisher: Some("Example".into()),
            source_id: "t".into(),
            source_title: "Example".into(),
            weight: 1.0,
            hinted_lanes: vec![lane.into()],
            lanes: vec![lane.into()],
            tokens: title_tokens(title),
            also: vec![],
        }
    }

    #[test]
    fn user_premise_is_checked_against_the_tape() {
        let quotes = vec![
            quote("CL=F", "oil", "price", 86.5, 82.4),
            quote("GC=F", "gold", "price", 3640.0, 3645.0),
            quote("^IXIC", "tech", "price", 24600.0, 24300.0),
            quote("^TNX", "rates", "yield", 5.03, 4.90),
        ];
        let moves = moves_from(&quotes);
        let premises = premises_of("油价暴涨、科技与黄金下跌", &moves);
        let oil = premises.iter().find(|p| p.subject == "oil").unwrap();
        let tech = premises.iter().find(|p| p.subject == "tech").unwrap();
        let gold = premises.iter().find(|p| p.subject == "gold").unwrap();
        assert_eq!(oil.holds, Some(true));
        assert_eq!(tech.holds, Some(false));
        assert_eq!(gold.holds, None);
        let rows = vec![Ranked {
            item: item("Brent rises after Hormuz tanker risk", "oil"),
            score: 2.0,
            id: "a".into(),
        }];
        let brief = build_brief(&rows, &quotes, &moves, "油价暴涨、科技与黄金下跌", 1_700_000_000);
        assert_eq!(brief.regime_id, "inflation_with_bid");
        assert!(brief.premises.iter().any(|p| p.holds == Some(false)));
    }

    #[test]
    fn supply_and_duration_when_oil_up_tech_and_gold_down() {
        let quotes = vec![
            quote("CL=F", "oil", "price", 90.0, 86.0),
            quote("GC=F", "gold", "price", 3500.0, 3560.0),
            quote("^IXIC", "tech", "price", 23000.0, 23600.0),
            quote("^TNX", "rates", "yield", 5.10, 4.96),
        ];
        let moves = moves_from(&quotes);
        let (id, _, _) = regime(&moves);
        assert_eq!(id, "supply_and_duration");
    }

    #[test]
    fn folds_near_duplicate_headlines() {
        let rows = vec![
            Ranked {
                item: {
                    let mut row = item("Oil jumps on Hormuz attacks today", "oil");
                    row.source_title = "Desk".into();
                    row
                },
                score: 1.0,
                id: "1".into(),
            },
            Ranked {
                item: {
                    let mut row = item("Oil jumps on Hormuz attacks", "oil");
                    row.source_title = "Wire".into();
                    row
                },
                score: 0.9,
                id: "2".into(),
            },
        ];
        let folded = fold(rows);
        assert_eq!(folded.len(), 1);
        assert!(!folded[0].item.also.is_empty());
    }
}
