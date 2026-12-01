pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in data {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

pub fn clean_query(raw: &str) -> String {
    let folded: String = raw
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    let joined = folded.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(180).collect()
}

pub fn host_of(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let hostport = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = hostport.split('@').next_back().unwrap_or(hostport);
    host.split(':').next().unwrap_or(host).to_ascii_lowercase()
}

pub fn form_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

pub fn path_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

pub fn is_cjk(ch: char) -> bool {
    ('\u{3400}'..='\u{9fff}').contains(&ch)
}

pub fn truncate_chars(value: &str, max_chars: usize) -> String {
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_string();
    }
    let mut out: String = value.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn strip_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(rel) = input[i + 1..].find(';') {
                let entity = &input[i + 1..i + 1 + rel];
                let replacement = match entity {
                    "amp" => Some("&"),
                    "lt" => Some("<"),
                    "gt" => Some(">"),
                    "quot" => Some("\""),
                    "apos" => Some("'"),
                    "nbsp" => Some(" "),
                    _ => None,
                };
                if let Some(replacement) = replacement {
                    out.push_str(replacement);
                    i += rel + 2;
                    continue;
                }
            }
        }
        out.push(input[i..].chars().next().unwrap());
        i += input[i..].chars().next().unwrap().len_utf8();
    }
    out
}

/// Split a Google News style "Headline - Publisher" suffix when the tail is short.
pub fn split_publisher(title: &str) -> (String, Option<String>) {
    let title = title.trim();
    if let Some((head, tail)) = title.rsplit_once(" - ") {
        let head = head.trim();
        let tail = tail.trim();
        if !head.is_empty()
            && tail.chars().count() <= 40
            && !tail.contains(" - ")
            && !tail.contains('。')
        {
            return (head.to_string(), Some(tail.to_string()));
        }
    }
    (title.to_string(), None)
}

pub fn normalize_title(title: &str) -> String {
    let lower = title.to_lowercase();
    let kept: String = lower
        .chars()
        .filter(|ch| ch.is_alphanumeric() || is_cjk(*ch) || ch.is_whitespace())
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn title_tokens(title: &str) -> Vec<String> {
    let norm = normalize_title(title);
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut cjk: Vec<char> = Vec::new();
    let flush_word = |word: &mut String, tokens: &mut Vec<String>| {
        if word.len() >= 3 && !STOP.contains(&word.as_str()) {
            tokens.push(std::mem::take(word));
        } else {
            word.clear();
        }
    };
    let flush_cjk = |cjk: &mut Vec<char>, tokens: &mut Vec<String>| {
        if cjk.len() == 1 {
            tokens.push(cjk[0].to_string());
        } else if cjk.len() >= 2 {
            let chars = cjk.clone();
            for pair in chars.windows(2) {
                tokens.push(pair.iter().collect());
            }
        }
        cjk.clear();
    };
    for ch in norm.chars() {
        if ch.is_ascii_alphanumeric() {
            flush_cjk(&mut cjk, &mut tokens);
            word.push(ch);
        } else if is_cjk(ch) {
            flush_word(&mut word, &mut tokens);
            cjk.push(ch);
        } else {
            flush_word(&mut word, &mut tokens);
            flush_cjk(&mut cjk, &mut tokens);
        }
    }
    flush_word(&mut word, &mut tokens);
    flush_cjk(&mut cjk, &mut tokens);
    tokens.sort();
    tokens.dedup();
    tokens
}

const STOP: &[&str] = &[
    "the", "and", "for", "with", "from", "after", "amid", "that", "this", "into", "over",
    "than", "its", "are", "was", "has", "have", "will", "not", "but", "you", "your",
];

pub fn jaccard(left: &[String], right: &[String]) -> f32 {
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let mut i = 0;
    let mut j = 0;
    let mut inter = 0usize;
    while i < left.len() && j < right.len() {
        match left[i].cmp(&right[j]) {
            std::cmp::Ordering::Equal => {
                inter += 1;
                i += 1;
                j += 1;
            }
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
        }
    }
    let union = left.len() + right.len() - inter;
    if union == 0 {
        0.0
    } else {
        inter as f32 / union as f32
    }
}

pub fn round_digits(value: f64, digits: i32) -> f64 {
    let factor = 10f64.powi(digits);
    (value * factor).round() / factor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_hosts() {
        assert_eq!(form_encode("油价 a"), "%E6%B2%B9%E4%BB%B7+a");
        assert_eq!(host_of("https://news.google.com/rss/search?q=1"), "news.google.com");
        assert_eq!(path_encode("CL=F"), "CL%3DF");
        assert_eq!(path_encode("^TNX"), "%5ETNX");
    }

    #[test]
    fn splits_publisher_and_overlaps_titles() {
        let (title, publisher) = split_publisher("Oil jumps on Hormuz attacks - Reuters");
        assert_eq!(title, "Oil jumps on Hormuz attacks");
        assert_eq!(publisher.as_deref(), Some("Reuters"));
        let a = title_tokens("原油价格因霍尔木兹袭击大涨");
        let b = title_tokens("霍尔木兹袭击推动原油价格上涨");
        assert!(jaccard(&a, &b) > 0.45, "jaccard={}", jaccard(&a, &b));
    }
}
