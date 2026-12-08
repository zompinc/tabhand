# Manual tests

What only a person at the machine can check. Run after changes to the area named.

## Connection (host, extension, install)

1. `cargo run -- install`, then load the unpacked extension in Chrome or Edge and in Firefox.
1. `cargo run -- doctor` lists one connected browser per loaded profile, each with its own handle (`b1`, `b2`).
1. The toolbar popup says "Connected as b1". With an MCP client running tabhand, the popup lists it under "Connected agents" by `--name` or folder.
1. Close the browser: within a few seconds `doctor` no longer lists it, and no `tabhand` host process is left running.
1. `cargo run -- uninstall`, then reload the extension: the popup shows "Not connected" and the badge says "off".
