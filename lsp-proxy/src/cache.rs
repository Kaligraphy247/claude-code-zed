use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{debug, warn};

const MAX_DIAGNOSTICS_PER_WORKSPACE: usize = 10_000;
const DIAGNOSTIC_MAX_AGE_SECONDS: u64 = 24 * 3600; // 24 hours

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticEntry {
    pub diagnostics: Vec<Diagnostic>,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnostic {
    pub range: Range,
    pub severity: Option<u32>,
    pub message: String,
    pub source: Option<String>,
    pub code: Option<serde_json::Value>,
    #[serde(rename = "relatedInformation")]
    pub related_information: Option<Vec<serde_json::Value>>,
    pub data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub line: u32,
    pub character: u32,
}

pub struct DiagnosticCache {
    cache_dir: PathBuf,
    workspace_hash: Option<String>,
    cache: HashMap<String, DiagnosticEntry>,
}

impl DiagnosticCache {
    pub fn new() -> Result<Self> {
        let home = dirs::home_dir().context("Failed to get home directory")?;
        let cache_dir = home.join(".claude-code-zed");

        fs::create_dir_all(&cache_dir).context("Failed to create cache directory")?;

        Ok(Self {
            cache_dir,
            workspace_hash: None,
            cache: HashMap::new(),
        })
    }

    pub fn set_workspace(&mut self, workspace_root: &str) -> Result<()> {
        // Hash the workspace root path
        let mut hasher = Sha256::new();
        hasher.update(workspace_root.as_bytes());
        let hash = format!("{:x}", hasher.finalize());
        let hash_prefix = &hash[..16];

        // Extract workspace name from path and normalize it
        let workspace_name = workspace_root
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("unknown");

        // Normalize workspace name: replace unsupported chars with underscore
        let normalized_name: String = workspace_name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();

        // Format: <hash>--<normalized-name>
        let workspace_hash = format!("{}--{}", hash_prefix, normalized_name);

        debug!("Workspace root: {}", workspace_root);
        debug!("Workspace hash: {}", workspace_hash);

        self.workspace_hash = Some(workspace_hash.clone());

        // Create workspace-specific cache directory
        let workspace_cache_dir = self.cache_dir.join(&workspace_hash);
        fs::create_dir_all(&workspace_cache_dir)
            .context("Failed to create workspace cache directory")?;

        // Load existing cache if it exists
        self.load_cache()?;

        Ok(())
    }

    fn cache_file_path(&self) -> Result<PathBuf> {
        let workspace_hash = self
            .workspace_hash
            .as_ref()
            .context("Workspace not initialized")?;
        Ok(self.cache_dir.join(workspace_hash).join("diagnostics.json"))
    }

    fn load_cache(&mut self) -> Result<()> {
        let cache_path = self.cache_file_path()?;

        if !cache_path.exists() {
            debug!("No existing cache found at {:?}", cache_path);
            return Ok(());
        }

        match fs::read_to_string(&cache_path) {
            Ok(contents) => {
                match serde_json::from_str::<HashMap<String, DiagnosticEntry>>(&contents) {
                    Ok(cache) => {
                        // Filter out expired diagnostics
                        let now = SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap()
                            .as_secs();

                        self.cache = cache
                            .into_iter()
                            .filter(|(_, entry)| {
                                let age = now.saturating_sub(entry.timestamp);
                                age < DIAGNOSTIC_MAX_AGE_SECONDS
                            })
                            .collect();

                        debug!("Loaded {} entries from cache", self.cache.len());
                    }
                    Err(e) => {
                        warn!("Failed to parse cache file, starting fresh: {}", e);
                        self.cache.clear();
                    }
                }
            }
            Err(e) => {
                warn!("Failed to read cache file, starting fresh: {}", e);
                self.cache.clear();
            }
        }

        Ok(())
    }

    pub fn update_diagnostics(&mut self, uri: String, diagnostics: Vec<Diagnostic>) -> Result<()> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        if diagnostics.is_empty() {
            // Empty diagnostics means the file is now clean
            self.cache.remove(&uri);
            debug!("Cleared diagnostics for {}", uri);
        } else {
            self.cache.insert(
                uri.clone(),
                DiagnosticEntry {
                    diagnostics,
                    timestamp,
                },
            );
            debug!("Updated diagnostics for {}", uri);
        }

        // Enforce size limit with FIFO eviction
        if self.cache.len() > MAX_DIAGNOSTICS_PER_WORKSPACE {
            let oldest_uri = self
                .cache
                .iter()
                .min_by_key(|(_, entry)| entry.timestamp)
                .map(|(uri, _)| uri.clone());

            if let Some(uri) = oldest_uri {
                self.cache.remove(&uri);
                debug!("Evicted oldest entry: {}", uri);
            }
        }

        self.save_cache()?;

        Ok(())
    }

    fn save_cache(&self) -> Result<()> {
        let cache_path = self.cache_file_path()?;

        let json =
            serde_json::to_string_pretty(&self.cache).context("Failed to serialize cache")?;

        fs::write(&cache_path, json).context("Failed to write cache file")?;

        debug!("Saved cache to {:?}", cache_path);

        Ok(())
    }

    pub fn clear(&mut self) -> Result<()> {
        self.cache.clear();
        self.save_cache()?;
        debug!("Cleared diagnostic cache");
        Ok(())
    }
}
