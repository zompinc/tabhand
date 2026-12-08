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

  const { origins = [] } = await api.permissions.getAll();
  const list = document.getElementById("sites");
  list.replaceChildren(
    ...origins.map((pattern) => {
      const li = document.createElement("li");
      li.textContent =
        pattern === "<all_urls>" ? "Every site" : pattern.replace(/\/\*$/, "");
      const remove = document.createElement("button");
      remove.textContent = "Remove";
      remove.onclick = async () => {
        await api.permissions.remove({ origins: [pattern] });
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

document.getElementById("allowAll").onclick = async () => {
  await api.permissions.request({ origins: ["<all_urls>"] });
  render();
};
document.getElementById("removeAll").onclick = async () => {
  const { origins = [] } = await api.permissions.getAll();
  if (origins.length > 0) await api.permissions.remove({ origins });
  render();
};

render();
