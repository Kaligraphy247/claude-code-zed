use anyhow::{Context, Result};
use serde_json::Value;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tracing::{debug, error, info};

use crate::cache::{Diagnostic, DiagnosticCache};

pub struct LspProxy {
    lsp_command: String,
    lsp_args: Vec<String>,
    cache: DiagnosticCache,
}

impl LspProxy {
    pub fn new(lsp_command: String, lsp_args: Vec<String>, cache: DiagnosticCache) -> Result<Self> {
        Ok(Self {
            lsp_command,
            lsp_args,
            cache,
        })
    }

    pub async fn run(&mut self) -> Result<()> {
        // Spawn the LSP server process
        let mut child = Command::new(&self.lsp_command)
            .args(&self.lsp_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .context(format!("Failed to spawn LSP server: {}", self.lsp_command))?;

        let mut child_stdin = child.stdin.take().context("Failed to get child stdin")?;
        let child_stdout = child.stdout.take().context("Failed to get child stdout")?;

        let stdin = tokio::io::stdin();
        let mut stdin_reader = BufReader::new(stdin);
        let mut stdout_reader = BufReader::new(child_stdout);
        let mut our_stdout = tokio::io::stdout();

        // Channels for message passing
        let (tx_to_lsp, mut rx_to_lsp) = mpsc::channel::<String>(10);
        let (tx_from_lsp, mut rx_from_lsp) = mpsc::channel::<String>(10);

        // Task: Read from our stdin (Zed) and send to channel
        let read_stdin_task = tokio::spawn(async move {
            loop {
                match Self::read_message(&mut stdin_reader).await {
                    Ok(Some(message)) => {
                        if tx_to_lsp.send(message).await.is_err() {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        error!("Error reading from stdin: {}", e);
                        break;
                    }
                }
            }
        });

        // Task: Read from LSP stdout and send to channel
        let read_lsp_task = tokio::spawn(async move {
            loop {
                match Self::read_message(&mut stdout_reader).await {
                    Ok(Some(message)) => {
                        if tx_from_lsp.send(message).await.is_err() {
                            break;
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        error!("Error reading from LSP: {}", e);
                        break;
                    }
                }
            }
        });

        // Main processing loop
        loop {
            tokio::select! {
                // Messages from Zed → process and forward to LSP
                Some(message) = rx_to_lsp.recv() => {
                    // Process message (capture initialize)
                    if let Err(e) = self.process_client_message(&message) {
                        error!("Error processing client message: {}", e);
                    }

                    // Forward to LSP
                    if let Err(e) = Self::write_message(&mut child_stdin, &message).await {
                        error!("Failed to write to LSP: {}", e);
                        break;
                    }
                }

                // Messages from LSP → process and forward to Zed
                Some(message) = rx_from_lsp.recv() => {
                    // Process message (capture diagnostics, shutdown)
                    if let Err(e) = self.process_server_message(&message) {
                        error!("Error processing server message: {}", e);
                    }

                    // Forward to our stdout
                    if let Err(e) = Self::write_message(&mut our_stdout, &message).await {
                        error!("Failed to write to stdout: {}", e);
                        break;
                    }
                }

                else => break,
            }
        }

        read_stdin_task.abort();
        read_lsp_task.abort();
        let _ = child.wait().await;

        Ok(())
    }

    async fn read_message<R: AsyncBufReadExt + Unpin>(
        reader: &mut R,
    ) -> Result<Option<String>> {
        let mut content_length: Option<usize> = None;

        // Read headers
        loop {
            let mut header = String::new();
            let bytes_read = reader.read_line(&mut header).await?;

            if bytes_read == 0 {
                return Ok(None); // EOF
            }

            let header = header.trim();
            if header.is_empty() {
                break; // Empty line indicates end of headers
            }

            if let Some(value) = header.strip_prefix("Content-Length:") {
                content_length = Some(value.trim().parse()?);
            }
        }

        // Read content
        if let Some(len) = content_length {
            let mut content = vec![0u8; len];
            reader.read_exact(&mut content).await?;
            Ok(Some(String::from_utf8(content)?))
        } else {
            Ok(None)
        }
    }

    async fn write_message<W: AsyncWriteExt + Unpin>(
        writer: &mut W,
        message: &str,
    ) -> Result<()> {
        let header = format!("Content-Length: {}\r\n\r\n", message.len());
        writer.write_all(header.as_bytes()).await?;
        writer.write_all(message.as_bytes()).await?;
        writer.flush().await?;
        Ok(())
    }

    fn process_client_message(&mut self, message: &str) -> Result<()> {
        // Try to parse as JSON-RPC
        let json: Value = match serde_json::from_str(message) {
            Ok(v) => v,
            Err(_) => return Ok(()), // Not JSON, skip
        };

        let method = json.get("method").and_then(|m| m.as_str());

        match method {
            Some("initialize") => {
                self.handle_initialize(&json)?;
            }
            Some("shutdown") => {
                self.handle_shutdown()?;
            }
            _ => {}
        }

        Ok(())
    }

    fn process_server_message(&mut self, message: &str) -> Result<()> {
        // Try to parse as JSON-RPC
        let json: Value = match serde_json::from_str(message) {
            Ok(v) => v,
            Err(_) => return Ok(()), // Not JSON, skip
        };

        let method = json.get("method").and_then(|m| m.as_str());

        if method == Some("textDocument/publishDiagnostics") {
            self.handle_publish_diagnostics(&json)?;
        }

        Ok(())
    }

    fn handle_initialize(&mut self, message: &Value) -> Result<()> {
        // Extract workspace root from initialize params
        if let Some(params) = message.get("params") {
            let workspace_root = params
                .get("rootUri")
                .and_then(|v| v.as_str())
                .or_else(|| params.get("rootPath").and_then(|v| v.as_str()));

            if let Some(root) = workspace_root {
                info!("Initializing workspace: {}", root);
                self.cache.set_workspace(root)?;
            }
        }

        Ok(())
    }

    fn handle_shutdown(&mut self) -> Result<()> {
        info!("LSP shutdown requested, clearing diagnostics cache");
        self.cache.clear()?;
        Ok(())
    }

    fn handle_publish_diagnostics(&mut self, message: &Value) -> Result<()> {
        if let Some(params) = message.get("params") {
            let uri = params
                .get("uri")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            let diagnostics: Vec<Diagnostic> = params
                .get("diagnostics")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();

            debug!(
                "Publishing {} diagnostics for {}",
                diagnostics.len(),
                uri
            );

            self.cache.update_diagnostics(uri, diagnostics)?;
        }

        Ok(())
    }
}
