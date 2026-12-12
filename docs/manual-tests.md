# Manual tests

What only a person at the machine can check. Run after changes to the area named.

## Connection (host, extension, install)

1. `cargo run -- install`, then load the unpacked extension in Chrome or Edge and in Firefox.
1. `cargo run -- doctor` lists one connected browser per loaded profile, each with its own handle (`b1`, `b2`).
1. The toolbar popup says "Connected as b1". With an MCP client running tabhand, the popup lists it under "Connected agents" by `--name` or folder.
1. Close the browser: within a few seconds `doctor` no longer lists it, and no `tabhand` host process is left running.
1. `cargo run -- uninstall`, then reload the extension: the popup shows "Not connected" and the badge says "off".

## Grants and options (popup, options page)

1. On a site, open the popup: it says the site is not allowed and offers "Allow on this site". An agent's `snapshot` on that tab fails with `permission_required`, and the toolbar button shows "!" on that tab.
1. Click "Allow on this site" and accept the browser's prompt: the "!" goes away, `tabs_context` shows the tab's URL and title, and the same `snapshot` works.
1. "Stop allowing this site" in the popup, or "Remove" on the options page: the next call is refused again.
1. Options, "Let agents open any website": off, `navigate` to an ungranted site fails with `navigation_not_allowed`; on, it loads (and the page is still unreadable until granted).
1. Options, "Let agents run their own JavaScript": off, `javascript_tool` fails with `javascript_disabled`; on, it runs on granted sites.
1. Popup, "Disconnect all agents": `status` from a running server lists no browser, and the popup offers "Reconnect", which brings it back.

## Automated end to end

A test build grants origins at install so no click is needed: `TABHAND_TEST_ORIGINS="http://127.0.0.1/*" node scripts/build-extension.mjs`. It goes to `artifacts/extension-test/` so it is never mistaken for the normal build in `artifacts/extension/`; never install it for real use. Load it with `--load-extension` in a fresh `--user-data-dir` each run: Edge disables a command-line extension when the same profile is started again.

## Trusted input and screenshots (Chromium)

1. With "Trusted input, screenshots and network details" off in the options page, `click` with `trusted: true` and `screenshot` fail with `trusted_input_off`. (With "Allow every site" on, `screenshot` still works through `captureVisibleTab`.)
1. Installing the extension warns that it can read and change data on all sites and access the page debugger. Turning the switch on asks nothing more, and the same calls work. Turning it off while a tab shows the debugging bar removes the bar at once.
1. `click` with `trusted: true` on a granted site: the browser shows its "started debugging this browser" bar, the page sees `isTrusted: true`, and the bar goes about 30 s after the last trusted call.
1. While the bar shows, close it with its Cancel button. The next trusted call on that tab fails with `trusted_input_stopped`; after the tab loads another page, it works again.
1. Open DevTools on the tab, then make a trusted call: it fails with `debugger_busy`.
1. `screenshot` of a tab behind another in its window: the tab shows for a moment, the previous tab comes back, and the saved PNG shows the requested tab.
1. `read_network` with `debugger: true` on a granted tab: the bar shows, the answer says recording started. Reload the page and read again: the page load is listed with its status and headers, and `cookie` or `authorization` read `[redacted]`. The bar stays about 5 minutes after the last such read, not 30 s.
1. While recording, close the bar: the next `read_network` with `debugger: true` fails with `trusted_input_stopped`, and the earlier records are gone once it works again.
1. Turn the option off: trusted calls fail with `trusted_input_off` again.
