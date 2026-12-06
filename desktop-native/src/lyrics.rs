use crate::models::LyricLine;
use serde_json::Value;

fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw in lrc.lines() {
        let trimmed = raw.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let Some(end) = trimmed.find(']') else {
            continue;
        };
        let ts = &trimmed[1..end];
        let text = trimmed[end + 1..].trim();
        if text.is_empty() {
            continue;
        }
        let Some((min_s, sec_s)) = ts.split_once(':') else {
            continue;
        };
        let (Ok(m), Ok(s)) = (min_s.parse::<f64>(), sec_s.parse::<f64>()) else {
            continue;
        };
        lines.push(LyricLine {
            time_sec: m * 60.0 + s,
            text: text.to_string(),
            translated: None,
        });
    }
    lines.sort_by(|a, b| a.time_sec.total_cmp(&b.time_sec));
    lines
}

fn parse_plain(plain: &str) -> Vec<LyricLine> {
    plain
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(|l| LyricLine {
            time_sec: -1.0,
            text: l.to_string(),
            translated: None,
        })
        .collect()
}

pub async fn fetch_lyrics(
    http: &reqwest::Client,
    title: &str,
    artist: &str,
    duration_sec: Option<f64>,
) -> Vec<LyricLine> {
    let mut url = format!(
        "https://lrclib.net/api/get?track_name={}&artist_name={}",
        url::form_urlencoded::byte_serialize(title.as_bytes()).collect::<String>(),
        url::form_urlencoded::byte_serialize(artist.as_bytes()).collect::<String>()
    );
    if let Some(d) = duration_sec {
        if d > 0.0 {
            url.push_str(&format!("&duration={}", d.round() as u64));
        }
    }

    let extract = |val: &Value| -> Vec<LyricLine> {
        if let Some(synced) = val.get("syncedLyrics").and_then(|v| v.as_str()) {
            let parsed = parse_lrc(synced);
            if !parsed.is_empty() {
                return parsed;
            }
        }
        if let Some(plain) = val.get("plainLyrics").and_then(|v| v.as_str()) {
            return parse_plain(plain);
        }
        Vec::new()
    };

    if let Ok(res) = http
        .get(&url)
        .header("user-agent", "Wavly/1.15.0")
        .send()
        .await
    {
        if res.status().is_success() {
            if let Ok(val) = res.json::<Value>().await {
                let got = extract(&val);
                if !got.is_empty() {
                    return got;
                }
            }
        }
    }

    // Fallback to fuzzy search endpoint
    let search_q = format!("{title} {artist}");
    let search_url = format!(
        "https://lrclib.net/api/search?q={}",
        url::form_urlencoded::byte_serialize(search_q.as_bytes()).collect::<String>()
    );
    if let Ok(res) = http
        .get(&search_url)
        .header("user-agent", "Wavly/1.15.0")
        .send()
        .await
    {
        if let Ok(Value::Array(arr)) = res.json::<Value>().await {
            for item in arr.iter().take(3) {
                let got = extract(item);
                if !got.is_empty() {
                    return got;
                }
            }
        }
    }
    Vec::new()
}

pub async fn translate_lines(
    http: &reqwest::Client,
    lines: &[LyricLine],
    target_lang: &str,
) -> Vec<Option<String>> {
    if lines.is_empty() {
        return Vec::new();
    }
    let joined = lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={}",
        target_lang,
        url::form_urlencoded::byte_serialize(joined.as_bytes()).collect::<String>()
    );
    let Ok(res) = http.get(&url).send().await else {
        return vec![None; lines.len()];
    };
    let Ok(val) = res.json::<Value>().await else {
        return vec![None; lines.len()];
    };
    let mut full = String::new();
    if let Some(arr) = val.get(0).and_then(|v| v.as_array()) {
        for seg in arr {
            if let Some(part) = seg.get(0).and_then(|v| v.as_str()) {
                full.push_str(part);
            }
        }
    }
    let split: Vec<String> = full.lines().map(|s| s.trim().to_string()).collect();
    (0..lines.len())
        .map(|i| {
            split.get(i).and_then(|tr| {
                if tr.is_empty() || tr.eq_ignore_ascii_case(&lines[i].text) {
                    None
                } else {
                    Some(tr.clone())
                }
            })
        })
        .collect()
}
