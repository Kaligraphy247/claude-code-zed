use anyhow::Result;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tracing::{debug, error, info};

use crate::mcp::{MCPRequest, MCPResponse, MCPServer};

/// Run the MCP server in stdio mode
///
/// This mode implements the MCP stdio transport as specified in:
/// https://modelcontextprotocol.io/specification/2025-03-26/basic/transports
///
/// Messages are newline-delimited JSON-RPC over stdin/stdout
pub async fn run_stdio_server() -> Result<()> {
    info!("Starting MCP server in stdio mode");
    info!("Reading JSON-RPC messages from stdin, writing responses to stdout");
    info!("Logs are written to stderr");

    let stdin = tokio::io::stdin();
    let stdout = tokio::io::stdout();

    let mut reader = BufReader::new(stdin).lines();
    let mut writer = tokio::io::BufWriter::new(stdout);

    let mcp_handler = MCPServer::new();

    info!("MCP server ready, waiting for messages...");

    // Main message loop
    while let Ok(Some(line)) = reader.next_line().await {
        // Skip empty lines
        if line.trim().is_empty() {
            continue;
        }

        debug!("Received message: {}", line);

        // Parse JSON-RPC request
        let request: MCPRequest = match serde_json::from_str(&line) {
            Ok(req) => req,
            Err(e) => {
                error!("Failed to parse JSON-RPC request: {}", e);

                // Send error response for malformed JSON
                let error_response = MCPResponse {
                    jsonrpc: "2.0".to_string(),
                    id: None,
                    result: None,
                    error: Some(crate::mcp::MCPError {
                        code: -32700, // Parse error
                        message: "Parse error".to_string(),
                        data: Some(serde_json::json!({
                            "details": e.to_string()
                        })),
                    }),
                };

                if let Ok(response_json) = serde_json::to_string(&error_response) {
                    if let Err(e) = write_response(&mut writer, &response_json).await {
                        error!("Failed to write error response: {}", e);
                        break;
                    }
                }
                continue;
            }
        };

        debug!("Processing MCP request: method={}", request.method);

        // Handle the request using existing MCP handler
        match mcp_handler.handle_request(request).await {
            Ok(response) => {
                match serde_json::to_string(&response) {
                    Ok(response_json) => {
                        debug!("Sending response: {}", response_json);
                        if let Err(e) = write_response(&mut writer, &response_json).await {
                            error!("Failed to write response: {}", e);
                            break;
                        }
                    }
                    Err(e) => {
                        error!("Failed to serialize response: {}", e);
                    }
                }
            }
            Err(e) => {
                error!("Error handling request: {}", e);

                // Send internal error response
                let error_response = MCPResponse {
                    jsonrpc: "2.0".to_string(),
                    id: None,
                    result: None,
                    error: Some(crate::mcp::MCPError {
                        code: -32603, // Internal error
                        message: "Internal error".to_string(),
                        data: Some(serde_json::json!({
                            "details": e.to_string()
                        })),
                    }),
                };

                if let Ok(response_json) = serde_json::to_string(&error_response) {
                    if let Err(e) = write_response(&mut writer, &response_json).await {
                        error!("Failed to write error response: {}", e);
                        break;
                    }
                }
            }
        }
    }

    info!("MCP stdio server shutting down");
    Ok(())
}

/// Write a JSON-RPC response to stdout with newline delimiter
async fn write_response(
    writer: &mut tokio::io::BufWriter<tokio::io::Stdout>,
    response_json: &str,
) -> Result<()> {
    writer.write_all(response_json.as_bytes()).await?;
    writer.write_all(b"\n").await?;
    writer.flush().await?;
    Ok(())
}