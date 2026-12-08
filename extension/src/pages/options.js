// The options page: the riskier switches (off by default), a name for this
// profile, and the list of allowed sites.

const api = globalThis.browser;
const SWITCHES = ["allowNavigateAnywhere", "allowJavascript"];

async function render() {
  const stored = await api.storage.local.get([...SWITCHES, "profileName"]);
  for (const key of SWITCHES) {
    const box = document.getElementById(key);
    box.checked = stored[key] === true;
    box.onchange = () => api.storage.local.set({ [key]: box.checked });
  }
  const name = document.getElementById("profileName");
  name.value = stored.profileName ?? "";
  name.onchange = () =>
    api.storage.local.set({ profileName: name.value.trim() || null });

  const trusted = document.getElementById("trustedInput");
  if (!debuggerOptional()) {
    document.getElementById("trustedRow").hidden = true;
    document.getElementById("trustedNote").hidden = true;
  } else {
    trusted.checked = await api.permissions.contains({
      permissions: ["debugger"],
    });
    // Requested from this click, which is the user gesture the browser needs.
    trusted.onchange = async () => {
      if (trusted.checked) {
        trusted.checked = await api.permissions.request({
          permissions: ["debugger"],
        });
      } else {
        await api.permissions.remove({ permissions: ["debugger"] });
      }
    };
  }

  const origins = await allowedSites();
  const list = document.getElementById("sites");
  list.replaceChildren(
    ...origins.map((pattern) => {
      const li = document.createElement("li");
      li.textContent =
        pattern === "<all_urls>" ? "Every site" : pattern.replace(/\/\*$/, "");
      const remove = document.createElement("button");
      remove.textContent = "Remove";
      remove.onclick = async () => {
        await disallowSites([pattern]);
        render();
      };
      li.append(" ", remove);
      return li;
    }),
  );
  if (origins.length === 0) {
    const li = document.createElement("li");
    li.textContent = "None";
    list.append(li);
  }
}

// Firefox has no debugger API, so the switch is Chromium's only.
function debuggerOptional() {
  const optional = api.runtime.getManifest().optional_permissions ?? [];
  return optional.includes("debugger");
}

document.getElementById("allowAll").onclick = async () => {
  await allowSites(["<all_urls>"]);
  render();
};
document.getElementById("removeAll").onclick = async () => {
  await disallowSites([
    ...new Set([...(await chosenGrants()), ...(await allowedSites())]),
  ]);
  render();
};

render();
