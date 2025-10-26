# Claude Code Zed Integration

**On-demand LSP diagnostics for Claude Code CLI via Zed editor**

A comprehensive integration that connects Claude Code CLI with Zed editor, providing both selection tracking and real-time diagnostic access.

## Features

### ✅ Implemented (Phase 1 & 2)

- **📝 Text Selection Sharing**: Selected text in Zed is automatically available to Claude Code CLI
- **🔍 On-Demand Diagnostics**: Claude can query LSP diagnostics (errors, warnings, hints) when needed via MCP tool
- **🌐 Multi-Language Support**: Works with any LSP server (Rust, TypeScript, Python, Go, etc.)
- **⚡ Transparent LSP Proxy**: Zero-overhead message forwarding
- **🗂️ Per-Workspace Caching**: Diagnostics isolated by workspace
- **🔄 Auto-Setup**: One command to configure all Zed LSP servers
- **🎯 Smart Filtering**: Filter diagnostics by file, severity, or source
- **🔌 MCP Integration**: `getDiagnostics` tool available to Claude Code CLI

### 🚧 In Progress

- **End-to-End Testing**: Full workflow testing with Claude Code CLI
- **Documentation**: Usage examples and troubleshooting

## Quick Start

### Prerequisites

- Zed editor installed
- Claude Code CLI installed
- Rust toolchain with `wasm32-wasi` target:
  ```bash
  rustup target add wasm32-wasi
  ```

### Installation

1. **Clone the repository**:
   ```bash
   git clone https://github.com/jiahaoxiang2000/claude-code-zed.git
   cd claude-code-zed
   ```

2. **Build the LSP proxy**:
   ```bash
   cargo build --release -p lsp-proxy
   ```

3. **Auto-configure Zed LSP servers**:
   ```bash
   ./target/release/lsp-proxy setup
   ```

   This will:
   - Scan your Zed-managed LSP servers
   - Generate `.zed/settings.json` with proxy configuration
   - Merge with existing settings (creates backup if needed)

4. **Install the Zed extension**:
   - Open Zed
   - Press `Cmd+Shift+P` (macOS) / `Ctrl+Shift+P` (Linux/Windows)
   - Type `zed: install dev extension`
   - Select the `claude-code-extension` folder

5. **Restart Zed** to activate the integration

### Quick Test

1. Open this project in Zed
2. The LSP proxy will automatically start capturing diagnostics
3. Check the cache:
   ```bash
   ls -la ~/.claude-code-zed/
   ```

You should see a workspace-specific directory containing `diagnostics.json` with any errors/warnings from rust-analyzer.

## Architecture

### System Overview

```
┌─────────────────────────────────────────────────────────────┐
│                         Zed Editor                          │
│         (configured via .zed/settings.json)                 │
└────────────────┬────────────────────────────────────────────┘
                 │ stdio (JSON-RPC)
                 ↓
┌─────────────────────────────────────────────────────────────┐
│                   LSP Proxy (lsp-proxy)                     │
│  • Transparent bidirectional pass-through                   │
│  • Intercepts textDocument/publishDiagnostics               │
│  • Stores diagnostics in ~/.claude-code-zed/<workspace>/    │
│  • Handles workspace lifecycle (initialize/shutdown)        │
└────────────────┬────────────────────────────────────────────┘
                 │ stdio (JSON-RPC)
                 ↓
┌─────────────────────────────────────────────────────────────┐
│    Real LSP Server (rust-analyzer, tsserver, etc.)          │
└─────────────────────────────────────────────────────────────┘
```

### Components

1. **`lsp-proxy/`** - Transparent LSP proxy
   - Captures diagnostic notifications
   - Per-workspace caching (`~/.claude-code-zed/<workspace-hash>/`)
   - Automatic cleanup on workspace close
   - Built-in auto-setup command

2. **`claude-code-extension/`** - Zed extension (WASM)
   - Selection tracking
   - File reference handling
   - LSP server lifecycle management

3. **`claude-code-server/`** - WebSocket server
   - Bridges Zed ↔ Claude Code CLI
   - MCP protocol implementation
   - **`getDiagnostics` tool** - Query cached diagnostics with filtering

## How It Works

### Diagnostic Capture Flow

1. **Workspace Initialization**:
   - Zed sends `initialize` request → lsp-proxy
   - Proxy extracts workspace root and creates cache directory
   - Request forwarded to real LSP server

2. **Diagnostic Publishing**:
   - LSP server sends `textDocument/publishDiagnostics` → proxy
   - Proxy stores diagnostics in cache with timestamp
   - Notification forwarded to Zed (zero modification)

3. **Workspace Cleanup**:
   - Zed sends `shutdown` request → proxy
   - Proxy clears diagnostic cache
   - Request forwarded to LSP server

4. **Query Diagnostics**:
   - Claude Code calls `getDiagnostics` MCP tool
   - Tool reads cache from `~/.claude-code-zed/<hash>--<name>/diagnostics.json`
   - Applies optional filters (URI, severity, source)
   - Returns formatted diagnostics to Claude

### Cache Structure

```json
// ~/.claude-code-zed/<workspace-hash>/diagnostics.json
{
  "file:///path/to/file.rs": {
    "diagnostics": [
      {
        "range": {
          "start": {"line": 12, "character": 5},
          "end": {"line": 12, "character": 8}
        },
        "severity": 1,
        "message": "cannot find value `foo`",
        "source": "rustc",
        "code": "E0282"
      }
    ],
    "timestamp": 1761478599
  }
}
```

## Configuration

### Manual LSP Proxy Setup

If you prefer manual configuration instead of auto-setup:

**Project-specific** (`.zed/settings.json` in your project):
```json
{
  "lsp": {
    "rust-analyzer": {
      "binary": {
        "path": "./target/release/lsp-proxy",
        "arguments": ["/path/to/rust-analyzer"]
      }
    }
  }
}
```

**Global** (`~/.config/zed/settings.json`):
```json
{
  "lsp": {
    "rust-analyzer": {
      "binary": {
        "path": "/absolute/path/to/lsp-proxy",
        "arguments": ["rust-analyzer"]
      }
    }
  }
}
```

### Finding Zed's LSP Servers

Zed manages its own LSP servers:
- **macOS**: `~/Library/Application Support/Zed/languages/`
- **Linux**: `~/.local/share/zed/languages/`

Example paths:
- rust-analyzer: `~/Library/Application Support/Zed/languages/rust-analyzer/rust-analyzer-2025-08-25`
- gopls: `~/Library/Application Support/Zed/languages/gopls/gopls_0.20.0_go_1.24.6`

### Config Merging Behavior

When running `lsp-proxy setup`:

- **If `.zed/settings.json` doesn't exist**: Creates new config
- **If it exists and is valid JSON**: Merges LSP configs (preserves other settings)
- **If merge fails**: Creates backup at `.zed/settings.json.bak` and overwrites

## Development

### Building from Source

```bash
# Build all components
cargo build --release

# Build specific component
cargo build --release -p lsp-proxy
cargo build --release -p claude-code-server

# Build extension (requires wasm32-wasi target)
cd claude-code-extension
cargo build --target wasm32-wasi --release
```

### Testing the Proxy

1. **Run auto-setup**:
   ```bash
   ./target/release/lsp-proxy setup
   ```

2. **Open project in Zed** with some errors

3. **Check diagnostics are captured**:
   ```bash
   cat ~/.claude-code-zed/*/diagnostics.json | jq .
   ```

### LSP Proxy Commands

```bash
# Auto-configure Zed LSP servers
lsp-proxy setup [--project-dir <path>]

# Run as LSP proxy (normal mode)
lsp-proxy <lsp-server-command> [args...]

# Examples
lsp-proxy rust-analyzer
lsp-proxy gopls
lsp-proxy /path/to/custom-lsp --some-flag
```

## Using the getDiagnostics Tool

Once connected to Claude Code CLI via `/ide`, Claude can access diagnostics through the `getDiagnostics` MCP tool.

### Query All Diagnostics

Ask Claude:
```
What errors do I have in my code?
```

Claude will use the `getDiagnostics` tool to fetch all cached diagnostics from the current workspace.

### Filter by File

Ask Claude:
```
Show me errors in src/main.rs
```

The tool supports partial URI matching:
- `uri: "main.rs"` - Matches any file containing "main.rs"
- `uri: "src/lib"` - Matches files in src/ starting with "lib"

### Filter by Severity

Ask Claude:
```
Show me only errors (severity 1)
```

Severity levels:
- `1` - Error
- `2` - Warning
- `3` - Information
- `4` - Hint

### Filter by Source

Ask Claude:
```
Show me rustc errors
```

Filter by LSP source:
- `source: "rustc"` - Compiler errors
- `source: "rust-analyzer"` - Analyzer warnings
- `source: "eslint"` - ESLint diagnostics

### Combined Filters

```
Show me rustc errors in src/main.rs
```

Combines multiple filters for precise results.

### Tool Parameters

The `getDiagnostics` tool accepts:

```json
{
  "uri": "string (optional)",       // Partial file path match
  "severity": "number (optional)",   // 1=Error, 2=Warning, 3=Info, 4=Hint
  "source": "string (optional)"     // Diagnostic source (rustc, eslint, etc.)
}
```

## Cache Management

### Cache Location

- **Base directory**: `~/.claude-code-zed/`
- **Workspace cache**: `~/.claude-code-zed/<hash>--<workspace-name>/diagnostics.json`
- **Hash format**: `<16-char-sha256>--<normalized-workspace-name>`
  - Example: `912e60d598497dfb--claude-code-zed`

### Cache Policies

- **Retention**: Cleared on workspace close (`shutdown` request)
- **Expiration**: 24-hour safety net (filters out old diagnostics)
- **Size limit**: 10,000 diagnostics per workspace (FIFO eviction)
- **Isolation**: Separate cache per workspace

### Manual Cache Cleanup

```bash
# View all workspace caches
ls -la ~/.claude-code-zed/

# Clear specific workspace
rm -rf ~/.claude-code-zed/<workspace-hash>/

# Clear all caches
rm -rf ~/.claude-code-zed/
```

## Platform Support

| Platform | LSP Proxy | Zed Extension | claude-code-server |
|----------|-----------|---------------|-------------------|
| macOS (ARM) | ✅ | ✅ | ✅ |
| macOS (Intel) | ✅ | ✅ | ✅ |
| Linux (x86_64) | ✅ | ✅ | ✅ |
| Windows | ⚠️ (untested) | ❌ | ❌ |

## Troubleshooting

### LSP Proxy Issues

**Proxy not starting**:
```bash
# Check Zed logs
tail -f ~/Library/Logs/Zed/Zed.log

# Run Zed in foreground
zed --foreground .
```

**No diagnostics in cache**:
- Ensure the LSP server is running (check Zed's LSP status)
- Verify errors exist in your code
- Check proxy is configured correctly in `.zed/settings.json`

**Config merge failed**:
- Check `.zed/settings.json.bak` for your original config
- Manually merge if needed
- Ensure JSON is valid

### Extension Installation Issues

**"Failed to compile Rust extension"**:
```bash
# Install wasm32-wasi target
rustup target add wasm32-wasi

# Update Rust
rustup update
```

**Extension not activating**:
- Check you're editing a supported file type (`.rs`, `.js`, `.ts`, `.py`, `.md`)
- Restart Zed
- Reinstall extension via `zed: install dev extension`

### General Debugging

```bash
# Check if LSP proxy is running
ps aux | grep lsp-proxy

# View diagnostic cache
cat ~/.claude-code-zed/*/diagnostics.json | jq .

# Test proxy manually
echo 'Content-Length: 44\r\n\r\n{"jsonrpc":"2.0","method":"test","params":{}}' | \
  ./target/release/lsp-proxy rust-analyzer
```

## Project Status

### Phase 1 & 2: COMPLETE ✅

**Phase 1: LSP Proxy**
- ✅ LSP proxy implementation
- ✅ Diagnostic caching system
- ✅ Auto-setup command
- ✅ Workspace lifecycle management
- ✅ Config merging with backup
- ✅ Human-readable cache names

**Phase 2: MCP Integration**
- ✅ `getDiagnostics` MCP tool
- ✅ Filtering by file, severity, source
- ✅ Multi-workspace support
- ✅ Documentation and examples

### Next Steps

- ⏳ End-to-end testing with Claude Code CLI
- ⏳ Performance optimization for large workspaces
- ⏳ Additional diagnostic metadata

### Future Enhancements

- Diagnostic statistics/summary
- Workspace-wide queries
- Performance optimization for large projects
- Additional language support

## Contributing

This is an experimental integration project. Contributions welcome!

1. Fork the repository
2. Create a feature branch
3. Make your changes
4. Test thoroughly
5. Submit a pull request

## References

- [PLAN_A.md](PLAN_A.md) - Detailed implementation plan
- [Claude Code Protocol](https://github.com/coder/claudecode.nvim/blob/main/PROTOCOL.md)
- [LSP Specification](https://microsoft.github.io/language-server-protocol/)
- [Zed Extension API](https://zed.dev/docs/extensions)

## License

See [LICENSE](LICENSE) file for details.

## Acknowledgments

- Based on the Claude Code protocol from [claudecode.nvim](https://github.com/coder/claudecode.nvim)
- Inspired by [VS Code MCP Diagnostics Extension](https://github.com/newbpydev/mcp-diagnostics-extension)
- Built for the [Zed](https://zed.dev) editor

---

**Note**: This project is independently developed and not officially affiliated with Anthropic or Zed Industries.