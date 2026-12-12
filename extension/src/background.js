// tabhand background: connects to the native host, introduces this browser
// profile, and answers the requests servers send through it.
//
// Runs as a service worker on Chromium and as an event page on Firefox. An
// open native messaging port keeps either alive; an alarm reconnects after
// the browser has stopped it or the host was missing.

const api = globalThis.browser ?? globalThis.chrome;
const HOST_NAME = "com.zomp.tabhand";
const RECONNECT_ALARM = "tabhand-reconnect";

/** @type {any} */
let port = null;
const state = {
  connected: false,
  handle: null,
  hostVersion: null,
  servers: [],
  error: null,
};

async function profileInfo() {
  const stored = await api.storage.local.get(["profileId", "profileName"]);
  let profileId = stored.profileId;
  if (!profileId) {
    profileId = crypto.randomUUID();
    await api.storage.local.set({ profileId });
  }
  return { profileId, profileName: stored.profileName ?? null };
}

async function browserInfo() {
  if (api.runtime.getBrowserInfo) {
    const info = await api.runtime.getBrowserInfo();
    return { browser: "firefox", browserVersion: info.version };
  }
  const brands = navigator.userAgentData?.brands ?? [];
  const known = [
    ["Microsoft Edge", "edge"],
    ["Brave", "brave"],
    ["Google Chrome", "chrome"],
    ["Chromium", "chromium"],
  ];
  for (const [brand, browser] of known) {
    const match = brands.find((b) => b.brand === brand);
    if (match) return { browser, browserVersion: match.version };
  }
  return { browser: "chromium", browserVersion: "" };
}

async function connect() {
  if (port) return;
  let p;
  try {
    p = api.runtime.connectNative(HOST_NAME);
  } catch (e) {
    state.error = String(e?.message ?? e);
    return;
  }
  port = p;
  p.onMessage.addListener((message) => onHostMessage(p, message));
  p.onDisconnect.addListener(() => {
    // Chromium reports why in lastError, Firefox in port.error.
    const why = api.runtime.lastError?.message ?? p.error?.message;
    if (port === p) port = null;
    Object.assign(state, {
      connected: false,
      handle: null,
      servers: [],
      error: why ?? "The native host closed the connection.",
    });
    updateBadge();
  });
  const [profile, browser] = await Promise.all([profileInfo(), browserInfo()]);
  p.postMessage({
    type: "hello",
    ...browser,
    ...profile,
    extensionVersion: api.runtime.getManifest().version,
  });
}

function onHostMessage(p, message) {
  switch (message.type) {
    case "hello":
      Object.assign(state, {
        connected: true,
        handle: message.handle,
        hostVersion: message.hostVersion,
        error: null,
      });
      updateBadge();
      break;
    case "servers":
      state.servers = message.servers;
      updateBadge();
      break;
    case "request":
      handleRequest(message).then((reply) => {
        if (port === p) p.postMessage(reply);
      });
      break;
  }
}

async function handleRequest({ server, id, method, params }) {
  try {
    const handler = handlers[method];
    if (!handler) {
      throw toolError(
        "unknown_method",
        `The extension has no method ${method}.`,
        "list_tools",
      );
    }
    const result = await handler(params ?? {});
    return { type: "response", server, id, result };
  } catch (e) {
    return {
      type: "response",
      server,
      id,
      error: {
        code: e.code ?? "extension_error",
        message: String(e.message ?? e),
        recoveryAction: e.recoveryAction ?? "inspect_error",
      },
    };
  }
}

function toolError(code, message, recoveryAction) {
  return Object.assign(new Error(message), { code, recoveryAction });
}

const handlers = {
  // Without the "tabs" permission, the browser gives a tab's URL and title
  // only when its site is granted, so ungranted tabs come back without them.
  async tabs_context() {
    const tabs = await api.tabs.query({});
    return {
      tabs: tabs.map((t) => {
        const granted = typeof t.url === "string" && t.url !== "";
        return {
          id: t.id,
          windowId: t.windowId,
          index: t.index,
          active: t.active,
          status: t.status,
          access: granted ? "granted" : "not_granted",
          ...(granted ? { url: t.url, title: t.title } : {}),
        };
      }),
    };
  },
};

function updateBadge() {
  const text = state.connected ? "" : "off";
  api.action.setBadgeText({ text });
  api.action.setBadgeBackgroundColor({ color: "#9e9e9e" });
}

api.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (message?.type === "getState") {
    sendResponse({ ...state });
  } else if (message?.type === "reconnect") {
    connect().then(() => sendResponse({ ok: true }));
    return true;
  }
  return false;
});

api.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === RECONNECT_ALARM) connect();
});
api.alarms.create(RECONNECT_ALARM, { periodInMinutes: 0.5 });
api.runtime.onStartup.addListener(connect);
connect();
updateBadge();
