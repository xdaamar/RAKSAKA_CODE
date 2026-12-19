use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

const MAX_DOC_LINES: usize = 60;

/// Pure-Rust live documentation fetcher (`context7.com`, `docs.rs`, `registry.npmjs.org`).
/// Returns a concise, UTF-8 safe summary capped at 60 lines.
pub async fn fetch_live_docs(
    query: &str,
    library_hint: Option<&str>,
) -> Result<String, String> {
    let q = query.trim();
    let lib = library_hint.map(str::trim).filter(|s| !s.is_empty());
    if q.is_empty() && lib.is_none() {
        return Err("Query atau library_hint tidak boleh kosong.".to_string());
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent("RaksakaCode-LiveDocs/1.0")
        .build()
        .map_err(|e| format!("Gagal membuat HTTP client: {e}"))?;

    let target = lib.unwrap_or(q);
    let mut sections: Vec<String> = Vec::new();

    // 1. Try Context7 search API
    if let Ok(text) = query_context7(&client, target).await {
        if !text.is_empty() {
            sections.push(text);
        }
    }

    // 2. Try crates.io / docs.rs metadata if target looks like a Rust crate
    if sections.is_empty() && is_simple_package_name(target) {
        if let Ok(text) = query_crates_io(&client, target).await {
            if !text.is_empty() {
                sections.push(text);
            }
        }
    }

    // 3. Try npm registry metadata
    if sections.is_empty() && is_npm_package_name(target) {
        if let Ok(text) = query_npm_registry(&client, target).await {
            if !text.is_empty() {
                sections.push(text);
            }
        }
    }

    if sections.is_empty() {
        return Err(format!(
            "Tidak menemukan dokumentasi live untuk '{target}' (cek koneksi internet atau perjelas nama library)."
        ));
    }

    let combined = sections.join("\n\n");
    Ok(cap_lines(&combined, MAX_DOC_LINES))
}

async fn query_context7(client: &Client, query: &str) -> Result<String, String> {
    let resp = client
        .get("https://context7.com/api/v1/search")
        .query(&[("query", query)])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("context7 HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let results = val
        .get("results")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "no results array".to_string())?;
    if results.is_empty() {
        return Ok(String::new());
    }

    let mut lines = vec![format!("[context7] Hasil untuk '{query}':")];
    for item in results.iter().take(5) {
        let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("-");
        let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("-");
        let desc = item
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .lines()
            .next()
            .unwrap_or("");
        let short_desc = truncate_chars(desc, 140);
        lines.push(format!("- {title} ({id}): {short_desc}"));
    }
    Ok(lines.join("\n"))
}

async fn query_crates_io(client: &Client, crate_name: &str) -> Result<String, String> {
    let url = format!("https://crates.io/api/v1/crates/{crate_name}");
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("crates.io HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let krate = val
        .get("crate")
        .ok_or_else(|| "missing crate object".to_string())?;
    let name = krate
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(crate_name);
    let max_ver = krate
        .get("max_stable_version")
        .or_else(|| krate.get("max_version"))
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let desc = krate
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("(no description)");
    let repo = krate
        .get("repository")
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let docs_url = format!("https://docs.rs/{name}/{max_ver}/{name}/");

    let mut lines = vec![
        format!("[docs.rs / crates.io] {name} v{max_ver}"),
        format!("Deskripsi: {}", truncate_chars(desc, 200)),
        format!("Docs: {docs_url}"),
        format!("Repo: {repo}"),
    ];
    if let Some(versions) = val.get("versions").and_then(|v| v.as_array()) {
        if let Some(latest) = versions.first() {
            if let Some(feats) = latest.get("features").and_then(|v| v.as_object()) {
                let feat_names: Vec<&str> = feats.keys().take(12).map(String::as_str).collect();
                if !feat_names.is_empty() {
                    lines.push(format!("Features: {}", feat_names.join(", ")));
                }
            }
        }
    }
    Ok(lines.join("\n"))
}

async fn query_npm_registry(client: &Client, pkg: &str) -> Result<String, String> {
    let url = format!("https://registry.npmjs.org/{pkg}/latest");
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("npm HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await.map_err(|e| e.to_string())?;
    let name = val.get("name").and_then(|v| v.as_str()).unwrap_or(pkg);
    let ver = val.get("version").and_then(|v| v.as_str()).unwrap_or("-");
    let desc = val
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("(no description)");
    let homepage = val.get("homepage").and_then(|v| v.as_str()).unwrap_or("-");
    Ok(format!(
        "[npm] {name} v{ver}\nDeskripsi: {}\nHomepage: {homepage}",
        truncate_chars(desc, 200)
    ))
}

fn is_simple_package_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn is_npm_package_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 80
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '@' | '/' | '.'))
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{head}...")
    } else {
        head
    }
}

fn cap_lines(s: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    if lines.len() <= max_lines {
        return s.to_string();
    }
    let mut out = lines[..max_lines].join("\n");
    out.push_str(&format!("\n... ({} baris dipotong)", lines.len() - max_lines));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_chars_and_cap_lines_are_utf8_safe() {
        let emoji = "😎🔥🚀✅🧠⚡📌🇮🇩";
        let t = truncate_chars(emoji, 3);
        assert_eq!(t, "😎🔥🚀...");

        let many = (0..70)
            .map(|i| format!("baris {i} 😎"))
            .collect::<Vec<_>>()
            .join("\n");
        let capped = cap_lines(&many, MAX_DOC_LINES);
        assert!(capped.contains("baris 59 😎"));
        assert!(capped.contains("10 baris dipotong"));
    }

    #[tokio::test]
    async fn empty_query_returns_error() {
        let err = fetch_live_docs("   ", None).await.unwrap_err();
        assert!(!err.is_empty());
    }
}
