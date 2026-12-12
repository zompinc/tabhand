# tabhand

Let an AI agent work in the browser you already use: your real, signed-in Chrome, Edge, Brave or Firefox profile, on Windows, Linux and macOS, through the Model Context Protocol (MCP).

tabhand is an MCP server plus a browser extension. Each MCP client starts its own `tabhand` server. The browser starts a `tabhand` native host for the extension, and servers reach it over a named pipe or Unix socket that only your user can open; there is no network port. Sites are off-limits until you grant them from the toolbar button.

Status: early. The connection works end to end and the first tools are `status` and `tabs_context`; see [docs/design.md](docs/design.md) for where it is going.

Inspired by [MCPSafari](https://github.com/Epistates/MCPSafari), which does the same for Safari on macOS.

## Build

Needs Rust (the version is pinned in `rust-toolchain.toml`; rustup installs it), Node and pnpm.

```sh
pnpm install                       # pre-commit hook
cargo build
node scripts/build-extension.mjs   # artifacts/extension/{chromium,firefox}
```

## Run

1. Register the native host with every installed browser. This copies the binary to the per-user data directory (`%LOCALAPPDATA%	abhand` on Windows) and registers that copy:

   ```sh
   cargo run -- install
   ```

1. Load the extension:
   - Chrome, Edge, Brave: open the extensions page, turn on developer mode, choose "Load unpacked" and pick `artifacts/extension/chromium`.
   - Firefox: open `about:debugging#/runtime/this-firefox`, choose "Load Temporary Add-on" and pick `artifacts/extension/firefox/manifest.json`. A temporary add-on lasts until Firefox restarts.

1. Check it: `cargo run -- doctor` lists the registrations and each connected browser profile.

1. Add the installed binary to your MCP client, for example Claude Code:

   ```sh
   claude mcp add --scope user tabhand -- "%LOCALAPPDATA%	abhandin	abhand.exe"
   ```

`cargo run -- uninstall` removes the registrations and the installed copy.

## License

MIT, see [LICENSE](LICENSE).
