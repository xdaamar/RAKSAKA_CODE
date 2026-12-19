use serde_json::Value;
use std::fs;
use std::path::Path;

const MAX_LINES: usize = 50;

/// Pure-Rust dependency & manifest auditor (`Cargo.toml`, `package.json`,
/// `requirements.txt`, `pyproject.toml`, `go.mod`). Returns <= 50 lines.
pub fn run_dependency_audit(root: &Path) -> Result<String, String> {
    if !root.exists() {
        return Err(format!("Workspace tidak ditemukan: {}", root.display()));
    }

    let mut lines: Vec<String> = Vec::new();
    let mut manifests_found = 0usize;

    let cargo = root.join("Cargo.toml");
    if cargo.exists() {
        manifests_found += 1;
        if let Ok(text) = fs::read_to_string(&cargo) {
            audit_cargo_toml(&text, &mut lines);
        }
    }

    let pkg = root.join("package.json");
    if pkg.exists() {
        manifests_found += 1;
        if let Ok(text) = fs::read_to_string(&pkg) {
            audit_package_json(&text, &mut lines);
        }
    }

    let reqs = root.join("requirements.txt");
    if reqs.exists() {
        manifests_found += 1;
        if let Ok(text) = fs::read_to_string(&reqs) {
            audit_requirements_txt(&text, &mut lines);
        }
    }

    let pyproject = root.join("pyproject.toml");
    if pyproject.exists() {
        manifests_found += 1;
        if let Ok(text) = fs::read_to_string(&pyproject) {
            audit_pyproject_toml(&text, &mut lines);
        }
    }

    let gomod = root.join("go.mod");
    if gomod.exists() {
        manifests_found += 1;
        if let Ok(text) = fs::read_to_string(&gomod) {
            audit_go_mod(&text, &mut lines);
        }
    }

    if manifests_found == 0 {
        return Ok(format!(
            "[dependency-audit] Tidak ada manifest dependency di {}.",
            root.display()
        ));
    }

    Ok(cap_lines(&lines, MAX_LINES))
}

fn audit_cargo_toml(text: &str, out: &mut Vec<String>) {
    out.push("[Cargo.toml]".to_string());
    let mut in_deps = false;
    let mut license: Option<String> = None;
    let mut dep_count = 0usize;
    let mut unpinned: Vec<String> = Vec::new();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let sec = line.trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
            in_deps = sec == "dependencies"
                || sec == "dev-dependencies"
                || sec == "build-dependencies"
                || sec == "workspace.dependencies";
            continue;
        }
        if line.starts_with("license") && license.is_none() {
            if let Some((_, val)) = line.split_once('=') {
                license = Some(val.trim().trim_matches('"').to_string());
            }
        }
        if in_deps {
            if let Some((name, val)) = line.split_once('=') {
                dep_count += 1;
                let v = val.trim();
                if v == "\"*\"" || v.contains("version = \"*\"") {
                    unpinned.push(name.trim().to_string());
                }
            }
        }
    }
    out.push(format!(
        "- Direct deps: {dep_count} | License: {}",
        license.as_deref().unwrap_or("unspecified")
    ));
    if !unpinned.is_empty() {
        out.push(format!("- [WARN] Wildcard version: {}", unpinned.join(", ")));
    }
}

fn audit_package_json(text: &str, out: &mut Vec<String>) {
    out.push("[package.json]".to_string());
    let Ok(val) = serde_json::from_str::<Value>(text) else {
        out.push("- [WARN] JSON parse failed".to_string());
        return;
    };
    let license = val
        .get("license")
        .and_then(|v| v.as_str())
        .unwrap_or("unspecified");
    let mut total = 0usize;
    let mut unpinned: Vec<String> = Vec::new();
    for key in ["dependencies", "devDependencies"] {
        if let Some(obj) = val.get(key).and_then(|v| v.as_object()) {
            total += obj.len();
            for (name, ver) in obj {
                let vs = ver.as_str().unwrap_or("");
                if vs == "*" || vs == "latest" || vs.is_empty() {
                    unpinned.push(name.clone());
                }
            }
        }
    }
    out.push(format!("- Direct deps: {total} | License: {license}"));
    if !unpinned.is_empty() {
        out.push(format!("- [WARN] Wildcard/latest: {}", unpinned.join(", ")));
    }
}

fn audit_requirements_txt(text: &str, out: &mut Vec<String>) {
    out.push("[requirements.txt]".to_string());
    let mut total = 0usize;
    let mut unpinned: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') {
            continue;
        }
        total += 1;
        if !line.contains("==") && !line.contains(">=") && !line.contains("~=") {
            unpinned.push(line.to_string());
        }
    }
    out.push(format!("- Packages: {total}"));
    if !unpinned.is_empty() {
        out.push(format!("- [WARN] Unpinned: {}", unpinned.join(", ")));
    }
}

fn audit_pyproject_toml(text: &str, out: &mut Vec<String>) {
    out.push("[pyproject.toml]".to_string());
    let deps_mentioned = text.matches("dependencies").count();
    let has_license = text.contains("license");
    out.push(format!(
        "- dependencies sections: {deps_mentioned} | license field: {has_license}"
    ));
}

fn audit_go_mod(text: &str, out: &mut Vec<String>) {
    out.push("[go.mod]".to_string());
    let mut go_ver = "-";
    let mut requires = 0usize;
    let mut in_block = false;
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("go ") {
            go_ver = rest.trim();
        } else if line.starts_with("require (") {
            in_block = true;
        } else if in_block && line == ")" {
            in_block = false;
        } else if (in_block && !line.is_empty() && !line.starts_with("//"))
            || line.starts_with("require ")
        {
            requires += 1;
        }
    }
    out.push(format!("- Go {go_ver} | Require entries: {requires}"));
}

fn cap_lines(lines: &[String], max_lines: usize) -> String {
    if lines.len() <= max_lines {
        return lines.join("\n");
    }
    let mut out = lines[..max_lines].join("\n");
    out.push_str(&format!("\n... ({} baris dipotong)", lines.len() - max_lines));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn audits_cargo_and_package_json_manifests() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("raksaka_dep_audit_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"demo\"\nlicense = \"MIT\"\n\n[dependencies]\nserde = \"1\"\nwild = \"*\"\n",
        )
        .unwrap();
        fs::write(
            dir.join("package.json"),
            r#"{"name":"web","license":"Apache-2.0","dependencies":{"react":"^18","bad":"latest"}}"#,
        )
        .unwrap();

        let report = run_dependency_audit(&dir).unwrap();
        assert!(report.contains("MIT"));
        assert!(report.contains("wild"));
        assert!(report.contains("Apache-2.0"));
        assert!(report.contains("bad"));

        let _ = fs::remove_dir_all(&dir);
    }
}
