import assert from "node:assert/strict";
import test from "node:test";
import vm from "node:vm";

import { extensionSource } from "./helpers/extension-sources.mjs";

// background-state.js with a browser that grants `browserGrants` and a stored
// record of what the user chose through tabhand's pages.
function loadState({ browserGrants, chosen }) {
    const context = vm.createContext({
        URL,
        setTimeout,
        clearTimeout,
        browser: {
            permissions: {
                contains: async ({ origins }) => origins.every((o) => browserGrants.includes(o)),
                getAll: async () => ({ origins: browserGrants }),
            },
            storage: { local: { get: async () => (chosen === undefined ? {} : { userGrants: chosen }) } },
        },
    });
    vm.runInContext(`${extensionSource("background-state.js")}
        globalThis.api = { loadGrantedOrigins, originGranted, effectiveGrants, allSites: () => allSitesGranted };`, context);
    return context.api;
}

test("a browser grant the user never made through tabhand allows nothing", async () => {
    // Firefox turned "Access your data for all websites" on by itself.
    const api = loadState({ browserGrants: ["<all_urls>", "https://a.example/*"], chosen: undefined });
    await api.loadGrantedOrigins();
    assert.equal(api.allSites(), false);
    assert.equal(api.originGranted("https://a.example"), false);
});

test("a site counts when chosen through tabhand and granted by the browser", async () => {
    const api = loadState({
        browserGrants: ["<all_urls>", "https://a.example/*"],
        chosen: ["https://a.example/*", "https://b.example/*"],
    });
    await api.loadGrantedOrigins();
    assert.equal(api.originGranted("https://a.example"), true);
    // Chosen, but the user since took it back in the browser.
    assert.equal(api.originGranted("https://b.example"), false);
    assert.deepEqual([...(await api.effectiveGrants())], ["https://a.example/*"]);
});

test("every site counts only when the user chose every site", async () => {
    const api = loadState({ browserGrants: ["<all_urls>"], chosen: ["<all_urls>"] });
    await api.loadGrantedOrigins();
    assert.equal(api.allSites(), true);
    assert.equal(api.originGranted("https://anything.example"), true);
});
