// The options page: the riskier switches (off by default), a name for this
// profile, and the list of allowed sites.

const SWITCHES = [
  "allowNavigateAnywhere",
  "allowJavascript",
  "allowTrustedInput",
];

async function render() {
  const stored = await api.storage.local.get([...SWITCHES, "profileName"]);
  for (const key of SWITCHES) {
    const box = /** @type {HTMLInputElement} */ (document.getElementById(key));
    box.checked = stored[key] === true;
    box.onchange = () => api.storage.local.set({ [key]: box.checked });
  }
  const name = /** @type {HTMLInputElement} */ (
    document.getElementById("profileName")
  );
  name.value = String(stored.profileName ?? "");
  name.onchange = () =>
    api.storage.local.set({ profileName: name.value.trim() || null });

  // Firefox has no debugger API, so the switch is Chromium's only.
  if (!debuggerOffered()) {
    document.getElementById("trustedRow").hidden = true;
    document.getElementById("trustedNote").hidden = true;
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

// Chrome refuses `debugger` as an optional permission, so the Chromium build
// asks for it at install and this switch decides whether tabhand uses it.
function debuggerOffered() {
  const permissions = api.runtime.getManifest().permissions ?? [];
  return permissions.includes("debugger");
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
