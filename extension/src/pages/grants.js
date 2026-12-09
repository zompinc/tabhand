// The record of the sites the user allowed through tabhand's own pages. The
// background counts a site only when it is in this record and the browser
// grants it too (see `effectiveGrants` in background-state.js).

const USER_GRANTS_KEY = "userGrants";

async function chosenGrants() {
  const stored = await globalThis.browser.storage.local.get(USER_GRANTS_KEY);
  const chosen = stored[USER_GRANTS_KEY];
  return Array.isArray(chosen) ? chosen : [];
}

// Must run straight from the click: browsers only show the permission prompt
// in response to a user gesture, and an await before it uses that up.
async function allowSites(patterns) {
  const granted = await globalThis.browser.permissions.request({
    origins: patterns,
  });
  if (!granted) return false;
  const chosen = await chosenGrants();
  await globalThis.browser.storage.local.set({
    [USER_GRANTS_KEY]: [...new Set([...chosen, ...patterns])],
  });
  return true;
}

// Forgotten first, so the site stops counting even if the browser keeps the
// permission (it can't take back one that came from somewhere else).
async function disallowSites(patterns) {
  const chosen = await chosenGrants();
  await globalThis.browser.storage.local.set({
    [USER_GRANTS_KEY]: chosen.filter((pattern) => !patterns.includes(pattern)),
  });
  try {
    await globalThis.browser.permissions.remove({ origins: patterns });
  } catch (_) {
    /* the record above is what counts */
  }
}

/** The sites in force, as the background counts them. */
async function allowedSites() {
  const { grants = [] } = await globalThis.browser.runtime.sendMessage({
    type: "getGrants",
  });
  return grants;
}
