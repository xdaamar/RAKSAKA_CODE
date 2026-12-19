use std::io::{Cursor, Read};
use std::path::Path;
use std::time::Duration;
use tokio::process::Command;

use crate::cli_probe::{probe_binary, raksaka_bin_dir};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const DUCKDB_WIN64_ZIP_URL: &str =
    "https://github.com/duckdb/duckdb/releases/latest/download/duckdb_cli-windows-amd64.zip";

#[derive(Debug, Clone)]
pub struct CliRepairResult {
    pub skill_id: String,
    pub ok: bool,
    pub detail: String,
}

/// Attempt to install/repair missing CLI dependencies for the given `skills_to_fix` IDs.
/// Never spawns visible CMD windows (`CREATE_NO_WINDOW`).
pub async fn repair_missing_clis<F>(
    skills_to_fix: &[String],
    mut on_log: F,
) -> Vec<CliRepairResult>
where
    F: FnMut(String) + Send,
{
    let mut results = Vec::with_capacity(skills_to_fix.len());

    for skill_id in skills_to_fix {
        let res = match skill_id.as_str() {
            "local-data" => repair_duckdb(&mut on_log).await,
            "live-docs" => repair_ctx7(&mut on_log).await,
            "sec-audit" => repair_semgrep(&mut on_log).await,
            "structural-code" => repair_ast_grep(&mut on_log).await,
            "web-client" => repair_agent_browser(&mut on_log).await,
            "git-ops" => repair_git(&mut on_log).await,
            other => CliRepairResult {
                skill_id: other.to_string(),
                ok: true,
                detail: "Tidak memerlukan CLI eksternal tambahan.".to_string(),
            },
        };
        results.push(res);
    }

    results
}

async fn repair_duckdb<F: FnMut(String)>(on_log: &mut F) -> CliRepairResult {
    if probe_binary("duckdb").is_some() {
        return CliRepairResult {
            skill_id: "local-data".to_string(),
            ok: true,
            detail: "duckdb.exe sudah tersedia.".to_string(),
        };
    }

    if let Some(bin_dir) = raksaka_bin_dir() {
        on_log("Mengunduh DuckDB Windows x64 CLI resmi ke RaksakaCode\\bin...".to_string());
        match download_and_extract_duckdb(&bin_dir).await {
            Ok(exe_path) => {
                return CliRepairResult {
                    skill_id: "local-data".to_string(),
                    ok: true,
                    detail: format!("DuckDB terpasang di {}", exe_path.display()),
                };
            }
            Err(err) => {
                on_log(format!(
                    "Unduhan langsung DuckDB gagal ({}); mencoba winget...",
                    err
                ));
            }
        }
    }

    if probe_binary("winget").is_some() {
        match run_silent_cmd(
            "winget",
            &[
                "install",
                "-e",
                "--id",
                "DuckDB.cli",
                "--silent",
                "--accept-package-agreements",
                "--accept-source-agreements",
            ],
        )
        .await
        {
            Ok(()) => CliRepairResult {
                skill_id: "local-data".to_string(),
                ok: true,
                detail: "DuckDB terpasang via winget.".to_string(),
            },
            Err(e) => CliRepairResult {
                skill_id: "local-data".to_string(),
                ok: false,
                detail: format!("Gagal memasang DuckDB: {}", e),
            },
        }
    } else {
        CliRepairResult {
            skill_id: "local-data".to_string(),
            ok: false,
            detail: "Gagal mengunduh DuckDB dan winget tidak tersedia.".to_string(),
        }
    }
}

async fn download_and_extract_duckdb(bin_dir: &Path) -> Result<std::path::PathBuf, String> {
    std::fs::create_dir_all(bin_dir).map_err(|e| format!("Gagal membuat folder bin: {}", e))?;

    let client = reqwest::Client::builder()
        .use_rustls_tls()
        .timeout(Duration::from_secs(45))
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(DUCKDB_WIN64_ZIP_URL)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let exe_bytes = extract_file_from_zip(&bytes, "duckdb.exe")?;
    let dest = bin_dir.join("duckdb.exe");
    let tmp = bin_dir.join("duckdb.exe.tmp");
    std::fs::write(&tmp, &exe_bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    Ok(dest)
}

pub fn extract_file_from_zip(zip_bytes: &[u8], target_filename: &str) -> Result<Vec<u8>, String> {
    let reader = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("ZIP invalid: {}", e))?;

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| format!("Gagal baca entry ZIP: {}", e))?;
        let name = file.name().rsplit('/').next().unwrap_or(file.name());
        if name.eq_ignore_ascii_case(target_filename) {
            let mut out = Vec::with_capacity(file.size() as usize);
            file.read_to_end(&mut out)
                .map_err(|e| format!("Gagal ekstrak {}: {}", target_filename, e))?;
            return Ok(out);
        }
    }

    Err(format!("{} tidak ditemukan di dalam arsip ZIP", target_filename))
}

async fn repair_ctx7<F: FnMut(String)>(on_log: &mut F) -> CliRepairResult {
    if probe_binary("ctx7").is_some() {
        return CliRepairResult {
            skill_id: "live-docs".to_string(),
            ok: true,
            detail: "ctx7 sudah tersedia.".to_string(),
        };
    }

    if probe_binary("npm").is_some() {
        on_log("Memasang ctx7 via npm...".to_string());
        match run_silent_cmd("cmd", &["/C", "npm", "install", "-g", "ctx7"]).await
        {
            Ok(()) => CliRepairResult {
                skill_id: "live-docs".to_string(),
                ok: true,
                detail: "ctx7 CLI terpasang via npm.".to_string(),
            },
            Err(e) => CliRepairResult {
                skill_id: "live-docs".to_string(),
                ok: false,
                detail: format!("Gagal install ctx7 via npm: {}", e),
            },
        }
    } else {
        CliRepairResult {
            skill_id: "live-docs".to_string(),
            ok: true,
            detail: "Built-in Pure-Rust live-docs aktif (opsional: Node.js/npm untuk ctx7 CLI)."
                .to_string(),
        }
    }
}

async fn repair_semgrep<F: FnMut(String)>(on_log: &mut F) -> CliRepairResult {
    if probe_binary("semgrep").is_some() {
        return CliRepairResult {
            skill_id: "sec-audit".to_string(),
            ok: true,
            detail: "semgrep sudah tersedia.".to_string(),
        };
    }

    if probe_binary("uv").is_some() {
        on_log("Memasang semgrep via uv tool install...".to_string());
        match run_silent_cmd("uv", &["tool", "install", "semgrep"]).await {
            Ok(()) => CliRepairResult {
                skill_id: "sec-audit".to_string(),
                ok: true,
                detail: "semgrep terpasang via uv.".to_string(),
            },
            Err(e) => CliRepairResult {
                skill_id: "sec-audit".to_string(),
                ok: false,
                detail: format!("Gagal install semgrep via uv: {}", e),
            },
        }
    } else if probe_binary("python").is_some() {
        on_log("Memasang semgrep via python -m pip install --user...".to_string());
        match run_silent_cmd("python", &["-m", "pip", "install", "--user", "semgrep"]).await {
            Ok(()) => CliRepairResult {
                skill_id: "sec-audit".to_string(),
                ok: true,
                detail: "semgrep terpasang via pip.".to_string(),
            },
            Err(e) => CliRepairResult {
                skill_id: "sec-audit".to_string(),
                ok: false,
                detail: format!("Gagal install semgrep via pip: {}", e),
            },
        }
    } else if probe_binary("py").is_some() {
        on_log("Memasang semgrep via py -m pip install --user...".to_string());
        match run_silent_cmd("py", &["-m", "pip", "install", "--user", "semgrep"]).await {
            Ok(()) => CliRepairResult {
                skill_id: "sec-audit".to_string(),
                ok: true,
                detail: "semgrep terpasang via py pip.".to_string(),
            },
            Err(e) => CliRepairResult {
                skill_id: "sec-audit".to_string(),
                ok: false,
                detail: format!("Gagal install semgrep via py pip: {}", e),
            },
        }
    } else {
        CliRepairResult {
            skill_id: "sec-audit".to_string(),
            ok: true,
            detail: "Menggunakan built-in Pure-Rust SAST engine di Windows (Semgrep CLI tidak mendukung native Windows).".to_string(),
        }
    }
}

async fn repair_ast_grep<F: FnMut(String)>(on_log: &mut F) -> CliRepairResult {
    if probe_binary("sg").is_some() || probe_binary("ast-grep").is_some() {
        return CliRepairResult {
            skill_id: "structural-code".to_string(),
            ok: true,
            detail: "ast-grep (sg) sudah tersedia.".to_string(),
        };
    }

    if probe_binary("cargo").is_some() {
        on_log("Memasang ast-grep via cargo install ast-grep --locked...".to_string());
        match run_silent_cmd("cargo", &["install", "ast-grep", "--locked"]).await {
            Ok(()) => CliRepairResult {
                skill_id: "structural-code".to_string(),
                ok: true,
                detail: "ast-grep terpasang via cargo.".to_string(),
            },
            Err(e) => CliRepairResult {
                skill_id: "structural-code".to_string(),
                ok: false,
                detail: format!("Gagal install ast-grep via cargo: {}", e),
            },
        }
    } else if probe_binary("npm").is_some() {
        on_log("Memasang @ast-grep/cli via npm...".to_string());
        match run_silent_cmd("cmd", &["/C", "npm", "install", "-g", "@ast-grep/cli"]).await {
            Ok(()) => CliRepairResult {
                skill_id: "structural-code".to_string(),
                ok: true,
                detail: "ast-grep terpasang via npm.".to_string(),
            },
            Err(e) => CliRepairResult {
                skill_id: "structural-code".to_string(),
                ok: false,
                detail: format!("Gagal install ast-grep via npm: {}", e),
            },
        }
    } else {
        CliRepairResult {
            skill_id: "structural-code".to_string(),
            ok: false,
            detail: "Membutuhkan Cargo atau Node.js/npm untuk install ast-grep (`sg`).".to_string(),
        }
    }
}

async fn repair_agent_browser<F: FnMut(String)>(on_log: &mut F) -> CliRepairResult {
    if probe_binary("agent-browser").is_some() {
        return CliRepairResult {
            skill_id: "web-client".to_string(),
            ok: true,
            detail: "agent-browser sudah tersedia.".to_string(),
        };
    }

    if probe_binary("npm").is_some() {
        on_log("Memasang agent-browser via npm...".to_string());
        match run_silent_cmd("cmd", &["/C", "npm", "install", "-g", "agent-browser"]).await {
            Ok(()) => CliRepairResult {
                skill_id: "web-client".to_string(),
                ok: true,
                detail: "agent-browser terpasang via npm.".to_string(),
            },
            Err(e) => CliRepairResult {
                skill_id: "web-client".to_string(),
                ok: false,
                detail: format!("Gagal install agent-browser: {}", e),
            },
        }
    } else {
        CliRepairResult {
            skill_id: "web-client".to_string(),
            ok: false,
            detail: "Membutuhkan Node.js/npm untuk agent-browser (Tier-1 HTTP tetap Ready)"
                .to_string(),
        }
    }
}

async fn repair_git<F: FnMut(String)>(on_log: &mut F) -> CliRepairResult {
    if probe_binary("git").is_some() {
        return CliRepairResult {
            skill_id: "git-ops".to_string(),
            ok: true,
            detail: "git sudah tersedia.".to_string(),
        };
    }

    if probe_binary("winget").is_some() {
        on_log("Memasang Git via winget...".to_string());
        match run_silent_cmd(
            "winget",
            &[
                "install",
                "-e",
                "--id",
                "Git.Git",
                "--silent",
                "--accept-package-agreements",
                "--accept-source-agreements",
            ],
        )
        .await
        {
            Ok(()) => CliRepairResult {
                skill_id: "git-ops".to_string(),
                ok: true,
                detail: "Git terpasang via winget.".to_string(),
            },
            Err(e) => CliRepairResult {
                skill_id: "git-ops".to_string(),
                ok: false,
                detail: format!("Gagal install Git via winget: {}", e),
            },
        }
    } else {
        CliRepairResult {
            skill_id: "git-ops".to_string(),
            ok: false,
            detail: "Git belum terpasang dan winget tidak tersedia.".to_string(),
        }
    }
}

async fn run_silent_cmd(program: &str, args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd.output().await.map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let msg = if !stderr.is_empty() { stderr } else { stdout };
        Err(format!("exit {}: {}", out.status, msg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn extracts_duckdb_exe_from_zip_bytes() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("nested/duckdb.exe", opts).unwrap();
            zw.write_all(b"MZ-fake-duckdb").unwrap();
            zw.finish().unwrap();
        }
        let extracted = extract_file_from_zip(buf.get_ref(), "duckdb.exe").unwrap();
        assert_eq!(extracted, b"MZ-fake-duckdb");
    }
}
