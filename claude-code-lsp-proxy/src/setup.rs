use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Platform-specific Zed languages directory
#[cfg(target_os = "macos")]
fn zed_languages_dir() -> Result<PathBuf> {
    let home = dirs::home_dir().context("Failed to get home directory")?;
    Ok(home.join("Library/Application Support/Zed/languages"))
}

/// UNTESTED
#[cfg(target_os = "linux")]
fn zed_languages_dir() -> Result<PathBuf> {
    let home = dirs::home_dir().context("Failed to get home directory")?;
    Ok(home.join(".local/share/zed/languages"))
}

/// UNTESTED
#[cfg(target_os = "windows")]
fn zed_languages_dir() -> Result<PathBuf> {
    let appdata = std::env::var("APPDATA").context("Failed to get APPDATA")?;
    Ok(PathBuf::from(appdata).join("Zed/languages"))
}

/// Find the LSP binary for a given language
fn find_lsp_binary(lang_dir: &Path, lang_name: &str) -> Option<PathBuf> {
    // Helper to find files matching a pattern
    let find_files = |pattern: &str| -> Vec<PathBuf> {
        walkdir::WalkDir::new(lang_dir)
            .max_depth(3)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .filter(|e| {
                let name = e.file_name().to_string_lossy();
                name.contains(pattern)
            })
            .map(|e| e.path().to_path_buf())
            .collect()
    };

    // Language-specific patterns
    match lang_name {
        "rust-analyzer" => {
            // Find rust-analyzer-YYYY-MM-DD
            find_files("rust-analyzer-")
                .into_iter()
                .filter(|p| !p.to_string_lossy().ends_with(".metadata"))
                .next()
        }
        "gopls" => {
            // Find gopls_X.Y.Z_go_X.Y.Z
            find_files("gopls_").into_iter().next()
        }
        "ruff" => {
            // Find ruff executable in platform-specific directory
            find_files("ruff")
                .into_iter()
                .filter(|p| {
                    let path_str = p.to_string_lossy();
                    path_str.contains("ruff-")
                        && !path_str.ends_with(".tar.gz")
                        && !path_str.ends_with(".metadata")
                })
                .next()
        }
        "clangd" => {
            // Find clangd in bin directory
            find_files("clangd")
                .into_iter()
                .filter(|p| p.to_string_lossy().contains("/bin/clangd"))
                .next()
        }
        "taplo-ls" | "taplo" => {
            // Find taplo binary
            find_files("taplo")
                .into_iter()
                .filter(|p| !p.to_string_lossy().contains(".tar.gz"))
                .next()
        }
        "package-version-server" => {
            // Find package-version-server-vX.Y.Z
            find_files("package-version-server-").into_iter().next()
        }
        "basedpyright" | "pyright" => {
            // Find langserver.index.js or similar
            find_files("index.js")
                .into_iter()
                .filter(|p| p.to_string_lossy().contains("langserver"))
                .next()
        }
        _ => {
            // Generic: find executable that matches language name
            // Exclude .so, .node, .md, .txt files
            walkdir::WalkDir::new(lang_dir)
                .max_depth(3)
                .into_iter()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file())
                .filter(|e| {
                    let name = e.file_name().to_string_lossy();
                    let is_executable = e
                        .metadata()
                        .ok()
                        .map(|m| {
                            #[cfg(unix)]
                            {
                                use std::os::unix::fs::PermissionsExt;
                                m.permissions().mode() & 0o111 != 0
                            }
                            // UNTESTED
                            #[cfg(not(unix))]
                            {
                                true
                            }
                        })
                        .unwrap_or(false);

                    is_executable
                        && !name.ends_with(".so")
                        && !name.ends_with(".node")
                        && !name.ends_with(".md")
                        && !name.ends_with(".txt")
                        && !name.ends_with(".metadata")
                })
                .map(|e| e.path().to_path_buf())
                .next()
        }
    }
}

/// Merge new LSP config with existing settings.json
fn merge_configs(
    settings_file: &Path,
    new_lsp_config: serde_json::Map<String, Value>,
) -> Result<Value> {
    // Read existing config
    let existing_content = fs::read_to_string(settings_file)?;
    let mut existing: Value = serde_json::from_str(&existing_content)
        .context("Failed to parse existing settings.json")?;

    // Ensure it's an object
    let existing_obj = existing
        .as_object_mut()
        .context("settings.json must be a JSON object")?;

    // Get or create the "lsp" key
    let lsp_entry = existing_obj
        .entry("lsp")
        .or_insert_with(|| json!({}));

    // Ensure "lsp" is an object
    let lsp_obj = lsp_entry
        .as_object_mut()
        .context("'lsp' field must be a JSON object")?;

    // Merge in the new LSP configs
    for (lang_name, lang_config) in new_lsp_config {
        lsp_obj.insert(lang_name, lang_config);
    }

    Ok(existing)
}

/// Generate .zed/settings.json for a project
pub fn generate_zed_config(project_dir: &str) -> Result<()> {
    let project_path = PathBuf::from(project_dir);
    let zed_dir = project_path.join(".zed");
    let settings_file = zed_dir.join("settings.json");

    println!("🔍 Scanning for Zed LSP servers...");

    let languages_dir = zed_languages_dir()?;
    if !languages_dir.exists() {
        anyhow::bail!(
            "Zed languages directory not found: {}",
            languages_dir.display()
        );
    }

    let mut lsp_config = serde_json::Map::new();
    let mut count = 0;

    // Scan each language directory
    for entry in fs::read_dir(&languages_dir)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }

        let lang_name = entry.file_name().to_string_lossy().to_string();
        let lang_dir = entry.path();

        if let Some(lsp_binary) = find_lsp_binary(&lang_dir, &lang_name) {
            println!("  ✅ Found: {} -> {}", lang_name, lsp_binary.display());

            lsp_config.insert(
                lang_name,
                json!({
                    "binary": {
                        "path": "./target/release/lsp-proxy",
                        "arguments": [lsp_binary.to_string_lossy()]
                    }
                }),
            );
            count += 1;
        } else {
            println!("  ⚠️  Skipped: {} (no binary found)", lang_name);
        }
    }

    // Create .zed directory if it doesn't exist
    fs::create_dir_all(&zed_dir)?;

    // Check if settings.json already exists
    let final_config = if settings_file.exists() {
        println!("📋 Existing .zed/settings.json found, attempting to merge...");

        match merge_configs(&settings_file, lsp_config.clone()) {
            Ok(merged) => {
                println!("✅ Successfully merged with existing config");
                merged
            }
            Err(e) => {
                // Backup the existing file
                let backup_file = zed_dir.join("settings.json.bak");
                println!("⚠️  Failed to merge config: {}", e);
                println!("📦 Creating backup at: {}", backup_file.display());

                fs::copy(&settings_file, &backup_file)?;

                println!("⚠️  Reason: Unable to safely merge configs");
                println!("   Your original config has been backed up");
                println!("   The new config will override settings.json");

                json!({
                    "lsp": lsp_config
                })
            }
        }
    } else {
        println!("✨ Creating new .zed/settings.json");
        json!({
            "lsp": lsp_config
        })
    };

    let json_str = serde_json::to_string_pretty(&final_config)?;
    fs::write(&settings_file, json_str)?;

    println!();
    println!("✨ Generated config for {} LSP servers", count);
    println!("📝 Config written to: {}", settings_file.display());
    println!("📝 Restart Zed to use the proxied LSP servers");
    println!();
    println!("💡 To check diagnostics cache:");
    println!("   ls -la ~/.claude-code-zed/");

    Ok(())
}
