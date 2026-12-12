const api = globalThis.browser ?? globalThis.chrome;

function serverLabel(s) {
  const folder = s.folder ?? "";
  const leaf = folder.split(/[\\/]/).filter(Boolean).pop() ?? "";
  return s.name || leaf || `server ${s.id}`;
}

async function render() {
  const state = await api.runtime.sendMessage({ type: "getState" });
  const status = document.getElementById("status");
  if (state.connected) {
    status.textContent = `Connected as ${state.handle}.`;
    status.className = "";
  } else {
    status.textContent = `Not connected: ${state.error ?? "starting"}. Is tabhand installed? Run "tabhand doctor".`;
    status.className = "error";
  }
  const list = document.getElementById("servers");
  list.replaceChildren(
    ...state.servers.map((s) => {
      const li = document.createElement("li");
      li.textContent = serverLabel(s);
      li.title = s.client ?? "";
      if (s.folder) {
        const folder = document.createElement("div");
        folder.className = "folder";
        folder.textContent = s.folder;
        li.append(folder);
      }
      return li;
    }),
  );
  if (state.servers.length === 0) {
    const li = document.createElement("li");
    li.textContent = "None";
    list.append(li);
  }
  document.getElementById("meta").textContent =
    `Extension ${api.runtime.getManifest().version}` +
    (state.hostVersion ? `, host ${state.hostVersion}` : "");
}

render();
