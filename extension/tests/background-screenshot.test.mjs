import assert from "node:assert/strict";
import test from "node:test";
import vm from "node:vm";

import { extensionSource } from "./helpers/extension-sources.mjs";

// background-trusted.js and background-page.js with the globals they take
// from the other background files stubbed.
function loadScreenshot({ manifest, allSitesGranted = false }) {
    const captured = [];
    const browser = {
        runtime: { getManifest: () => manifest },
        permissions: { contains: async () => false },
        storage: { onChanged: { addListener() {} } },
        tabs: {
            get: async (tabId) => ({ id: tabId, active: true, windowId: 1 }),
            // Records the call, then stops there: what follows is not tested.
            captureVisibleTab: async (windowId) => {
                captured.push(windowId);
                throw new Error("captured");
            },
            onUpdated: { addListener() {} },
            onRemoved: { addListener() {} },
        },
    };
    const context = vm.createContext({
        browser,
        navigator: { platform: "" },
        allSitesGranted,
        captures: new Map(),
        settings: { allowTrustedInput: false },
        SCREENSHOT_TOP_FRAME_ONLY: "",
        requireTopFrameTarget() {},
        ensureTabAccess: async () => {},
        capturePageContext: async () => ({}),
        assertTabShowing: async () => {},
        withPermissionDeadline: (promise) => promise,
        toolError(code, message) {
            const error = new Error(message);
            error.code = code;
            return error;
        },
    });
    vm.runInContext(`${extensionSource("background-trusted.js")}
        ${extensionSource("background-page.js")}
        globalThis.api = { handleScreenshot };`, context);
    return { api: context.api, captured };
}

test("on Chromium with the debugger switch off, a screenshot asks for it instead of failing in the browser", async () => {
    const { api, captured } = loadScreenshot({ manifest: { permissions: ["debugger"] } });
    await assert.rejects(api.handleScreenshot({ tabId: 7 }), (error) => {
        assert.equal(error.code, "trusted_input_off");
        assert.match(error.message, /options/);
        return true;
    });
    assert.deepEqual(captured, []);
});

test("in a browser without a debugger, a screenshot uses the tab capture", async () => {
    const { api, captured } = loadScreenshot({ manifest: { permissions: [] } });
    await assert.rejects(api.handleScreenshot({ tabId: 7 }), /captured/);
    assert.deepEqual(captured, [1]);
});
