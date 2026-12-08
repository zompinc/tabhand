# tabhand

Let an AI agent work in the browser you already use: your real, signed-in Chrome, Edge, Brave or Firefox profile, on Windows, Linux and macOS, through the Model Context Protocol (MCP).

tabhand is an MCP server plus a browser extension. Each MCP client starts its own `tabhand` server; the extension connects to it over an authenticated loopback WebSocket. Sites are off-limits until you grant them from the toolbar button.

Status: design stage. See [docs/design.md](docs/design.md).

Inspired by [MCPSafari](https://github.com/Epistates/MCPSafari), which does the same for Safari on macOS.

## Build

Not yet buildable.

## License

MIT, see [LICENSE](LICENSE).
