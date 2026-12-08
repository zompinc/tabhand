"use strict";

// Trusted input and screenshots through the Chrome DevTools Protocol
// (`chrome.debugger`), on Chromium only.
//
// Events sent with CDP's Input domain reach the page as `isTrusted` events, the
// same as a person's, without moving the user's pointer or needing the browser
// in front. The cost is the browser's "started debugging this browser" bar
// while the debugger is attached, so it attaches to one tab for the call that
// needs it and detaches after DETACH_AFTER_MS without use. Closing the bar
// detaches it; that tab then refuses trusted input until it navigates, so the
// user's "stop" is respected.
//
// `debugger` is an optional permission the user turns on in the options page.
// It is not limited by host permissions, so every command is preceded by the
// same grant check as the content-script tools, and a debugged tab that
// navigates to an ungranted site is detached at once.

const DEBUGGER_PROTOCOL_VERSION = "1.3";
const DETACH_AFTER_MS = 30_000;

/** @type {Map<number, ReturnType<typeof setTimeout>>} tabId to its idle-detach timer. */
const debuggedTabs = new Map();
/** @type {Set<number>} Tabs whose debugging bar the user closed. */
const debuggingRefusedTabs = new Set();

function trustedUnavailableError() {
    return toolError(
        "trusted_input_off",
        browser.debugger
            ? "Trusted input and screenshots are off. The user turns them on in tabhand's options "
                + "(\"Trusted input and screenshots\"), which asks the browser for the debugger permission. "
                + "Use synthetic input (omit trusted) meanwhile."
            : "This browser has no debugger API, so trusted input and screenshots through it aren't "
                + "available. Use synthetic input (omit trusted).",
        "ask_user",
    );
}

function debuggingRefusedError() {
    return toolError(
        "trusted_input_stopped",
        "The user closed the browser's debugging bar on this tab, which stops trusted input and "
            + "screenshots here until the tab loads another page. Use synthetic input, or ask the user.",
        "ask_user",
    );
}

async function debuggerPermitted() {
    if (!browser.debugger) return false;
    return browser.permissions.contains({ permissions: ["debugger"] });
}

function scheduleDetach(tabId) {
    clearTimeout(debuggedTabs.get(tabId));
    debuggedTabs.set(tabId, setTimeout(() => detachDebugger(tabId), DETACH_AFTER_MS));
}

async function detachDebugger(tabId) {
    clearTimeout(debuggedTabs.get(tabId));
    if (!debuggedTabs.delete(tabId)) return;
    try {
        await browser.debugger.detach({ tabId });
    } catch (_) { /* already gone */ }
}

// Runs `work` with a function that sends CDP commands to the tab. The grant is
// checked first, every time, since the debugger itself would let us act on
// any page.
async function withDebugger(tabId, work) {
    if (!(await debuggerPermitted())) throw trustedUnavailableError();
    if (debuggingRefusedTabs.has(tabId)) throw debuggingRefusedError();
    await ensureTabAccess(tabId);
    if (!debuggedTabs.has(tabId)) {
        try {
            await browser.debugger.attach({ tabId }, DEBUGGER_PROTOCOL_VERSION);
        } catch (err) {
            const message = String(err?.message ?? err);
            if (/already attached/i.test(message)) {
                throw toolError(
                    "debugger_busy",
                    "Another debugger, such as the browser's developer tools, is attached to this tab. "
                        + "Ask the user to close it, or use synthetic input.",
                    "ask_user",
                );
            }
            throw err;
        }
        debuggedTabs.set(tabId, undefined);
    }
    scheduleDetach(tabId);
    const send = (method, params = {}) => browser.debugger.sendCommand({ tabId }, method, params);
    return work(send);
}

if (browser.debugger) {
    browser.debugger.onDetach.addListener((source, reason) => {
        if (source.tabId === undefined) return;
        clearTimeout(debuggedTabs.get(source.tabId));
        debuggedTabs.delete(source.tabId);
        if (reason === "canceled_by_user") debuggingRefusedTabs.add(source.tabId);
    });
}

browser.tabs.onUpdated.addListener((tabId, changeInfo) => {
    if (!changeInfo.url) return;
    debuggingRefusedTabs.delete(tabId);
    if (debuggedTabs.has(tabId) && !originGranted(originOfUrl(changeInfo.url))) detachDebugger(tabId);
});
browser.tabs.onRemoved.addListener((tabId) => {
    clearTimeout(debuggedTabs.get(tabId));
    debuggedTabs.delete(tabId);
    debuggingRefusedTabs.delete(tabId);
});

// --- Keys ------------------------------------------------------------------

// CDP's modifier bits.
const CDP_MODIFIERS = { Alt: 1, Control: 2, Meta: 4, Shift: 8 };
const MODIFIER_ALIASES = {
    alt: "Alt", option: "Alt",
    control: "Control", ctrl: "Control",
    meta: "Meta", cmd: "Meta", command: "Meta", super: "Meta", win: "Meta",
    shift: "Shift",
};

// Named keys: DOM `key` to [DOM `code`, Windows virtual key code, text].
const NAMED_KEYS = {
    Enter: ["Enter", 13, "\r"], Tab: ["Tab", 9, ""], Escape: ["Escape", 27, ""],
    Backspace: ["Backspace", 8, ""], Delete: ["Delete", 46, ""], Insert: ["Insert", 45, ""],
    ArrowUp: ["ArrowUp", 38, ""], ArrowDown: ["ArrowDown", 40, ""],
    ArrowLeft: ["ArrowLeft", 37, ""], ArrowRight: ["ArrowRight", 39, ""],
    Home: ["Home", 36, ""], End: ["End", 35, ""], PageUp: ["PageUp", 33, ""], PageDown: ["PageDown", 34, ""],
    " ": ["Space", 32, " "], Space: ["Space", 32, " "],
};
for (let n = 1; n <= 12; n += 1) NAMED_KEYS[`F${n}`] = [`F${n}`, 111 + n, ""];
const KEY_ALIASES = { esc: "Escape", return: "Enter", del: "Delete", up: "ArrowUp", down: "ArrowDown", left: "ArrowLeft", right: "ArrowRight", space: " " };

const SHIFTED_PUNCTUATION = '~!@#$%^&*()_+{}|:"<>?';

// What one character or key name is as a CDP key event, without modifiers.
function keyDescription(name) {
    const alias = KEY_ALIASES[name.toLowerCase()];
    const key = alias ?? (NAMED_KEYS[name] ? name : null);
    if (key) {
        const [code, keyCode, text] = NAMED_KEYS[key];
        return { key: key === "Space" ? " " : key, code, keyCode, text };
    }
    if ([...name].length !== 1) return null;
    const ch = name;
    if (/^[a-z]$/i.test(ch)) {
        const upper = ch.toUpperCase();
        return { key: ch, code: `Key${upper}`, keyCode: upper.charCodeAt(0), text: ch, shift: ch !== ch.toLowerCase() };
    }
    if (/^[0-9]$/.test(ch)) return { key: ch, code: `Digit${ch}`, keyCode: ch.charCodeAt(0), text: ch };
    // Anything else is typed as text, which is what a page sees from a
    // keyboard layout it doesn't know.
    return { key: ch, code: "", keyCode: 0, text: ch, shift: SHIFTED_PUNCTUATION.includes(ch) };
}

// "Control+Shift+a" -> modifiers and the key. A lone "+" and a combination
// ending in "++" mean the plus key, as upstream's press_key reads them.
function parseKeyCombo(combo) {
    const parts = combo === "+" ? ["+"] : combo.endsWith("++") ? [...combo.slice(0, -2).split("+"), "+"] : combo.split("+");
    const keyName = parts.pop();
    let modifiers = 0;
    for (const part of parts) {
        const modifier = MODIFIER_ALIASES[part.toLowerCase()];
        if (!modifier) throw toolError("invalid_input", `Unknown modifier "${part}" in "${combo}"`, "fix_input");
        modifiers |= CDP_MODIFIERS[modifier];
    }
    const described = keyDescription(keyName ?? "");
    if (!described) throw toolError("invalid_input", `Unknown key "${keyName}" in "${combo}"`, "fix_input");
    return { modifiers, ...described };
}

async function sendKey(send, { key, code, keyCode, text, modifiers = 0, shift = false }) {
    const mods = modifiers | (shift ? CDP_MODIFIERS.Shift : 0);
    // A shortcut produces no text, as on a real keyboard.
    const produces = mods & (CDP_MODIFIERS.Control | CDP_MODIFIERS.Meta | CDP_MODIFIERS.Alt) ? "" : text;
    const common = { key, code, windowsVirtualKeyCode: keyCode, nativeVirtualKeyCode: keyCode, modifiers: mods };
    await send("Input.dispatchKeyEvent", { type: produces ? "keyDown" : "rawKeyDown", ...common, text: produces, unmodifiedText: produces });
    await send("Input.dispatchKeyEvent", { type: "keyUp", ...common });
}

// --- Pointer ---------------------------------------------------------------

async function pointerPoints(params) {
    requireTopFrameTarget(params, TRUSTED_TOP_FRAME_ONLY);
    // `windowVerified` skips the content script's "is the page focused" check,
    // which matters for OS input and not for CDP, which reaches the page as is.
    const points = await sendToContentScript(params.tabId, {
        action: "native_pointer_points",
        params: { ...params, windowVerified: true },
    });
    const at = (p) => ({ x: p.viewportX, y: p.viewportY });
    return { from: at(points.from), to: points.to ? at(points.to) : null };
}

const TRUSTED_TOP_FRAME_ONLY =
    "Trusted input reaches the top frame only, and this element is inside an iframe. "
    + "Omit trusted to use synthetic input, which works in every frame.";

function mouse(send, type, point, extra = {}) {
    return send("Input.dispatchMouseEvent", { type, x: point.x, y: point.y, ...extra });
}

async function trustedClick(params) {
    const { from } = await pointerPoints(params);
    return withDebugger(params.tabId, async (send) => {
        await mouse(send, "mouseMoved", from);
        const clicks = params.doubleClick ? 2 : 1;
        for (let count = 1; count <= clicks; count += 1) {
            await mouse(send, "mousePressed", from, { button: "left", buttons: 1, clickCount: count });
            await mouse(send, "mouseReleased", from, { button: "left", buttons: 0, clickCount: count });
        }
        return `Trusted ${clicks === 2 ? "double-click" : "click"} at (${Math.round(from.x)}, ${Math.round(from.y)})`;
    });
}

async function trustedHover(params) {
    const { from } = await pointerPoints(params);
    return withDebugger(params.tabId, async (send) => {
        await mouse(send, "mouseMoved", from);
        return `Trusted hover at (${Math.round(from.x)}, ${Math.round(from.y)})`;
    });
}

const DRAG_STEPS = 10;

async function trustedDrag(params) {
    const { from, to } = await pointerPoints(params);
    if (!to) throw toolError("invalid_input", "drag needs a target: toUid or toSelector", "fix_input");
    return withDebugger(params.tabId, async (send) => {
        await mouse(send, "mouseMoved", from);
        await mouse(send, "mousePressed", from, { button: "left", buttons: 1, clickCount: 1 });
        try {
            for (let step = 1; step <= DRAG_STEPS; step += 1) {
                const t = step / DRAG_STEPS;
                await mouse(send, "mouseMoved", { x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t }, { button: "left", buttons: 1 });
                await delay(16);
            }
        } finally {
            await mouse(send, "mouseReleased", to, { button: "left", buttons: 0, clickCount: 1 });
        }
        return `Trusted drag from (${Math.round(from.x)}, ${Math.round(from.y)}) to (${Math.round(to.x)}, ${Math.round(to.y)})`;
    });
}

// --- Keyboard --------------------------------------------------------------

const MAX_TRUSTED_TEXT = 1000;
const SELECT_ALL = /Mac/i.test(navigator.platform ?? "") ? "Meta+a" : "Control+a";

async function focusTarget(params) {
    if (!params.uid && !params.selector) return;
    await sendToContentScript(params.tabId, { action: "prepare_native_input", params: { uid: params.uid, selector: params.selector } });
}

async function trustedTypeText(params) {
    const text = String(params.text ?? "");
    if ([...text].length > MAX_TRUSTED_TEXT) {
        throw toolError("invalid_input", `Trusted typing sends one key per character and is for short text; ${MAX_TRUSTED_TEXT} characters at most. Omit trusted for longer text.`, "fix_input");
    }
    await focusTarget(params);
    return withDebugger(params.tabId, async (send) => {
        if (params.clearFirst) {
            await sendKey(send, parseKeyCombo(SELECT_ALL));
            await sendKey(send, parseKeyCombo("Backspace"));
        }
        for (const ch of text) {
            if (ch === "\n") await sendKey(send, parseKeyCombo("Enter"));
            else if (ch === "\t") await sendKey(send, parseKeyCombo("Tab"));
            else await sendKey(send, keyDescription(ch));
        }
        if (params.submitKey) await sendKey(send, parseKeyCombo(String(params.submitKey)));
        return `Trusted typing: ${[...text].length} character(s)${params.submitKey ? `, then ${params.submitKey}` : ""}`;
    });
}

async function trustedPressKey(params) {
    const combo = parseKeyCombo(String(params.key ?? ""));
    await focusTarget(params);
    return withDebugger(params.tabId, async (send) => {
        await sendKey(send, combo);
        return `Trusted key press: ${params.key}`;
    });
}

const TRUSTED_HANDLERS = new Map([
    ["click", trustedClick],
    ["hover", trustedHover],
    ["drag", trustedDrag],
    ["type_text", trustedTypeText],
    ["press_key", trustedPressKey],
]);

// --- Screenshots -------------------------------------------------------------

const MAX_SCREENSHOT_PADDING = 200;

// The visible part of the tab, or one element of it, as PNG. Through CDP when
// the user turned trusted input and screenshots on; otherwise only when every
// site is granted, since Chromium's captureVisibleTab needs `<all_urls>`.
async function trustedScreenshot(params, tabId, tab) {
    const target = params.uid || params.selector
        ? await sendToContentScript(tabId, { action: "element_rect", params: { uid: params.uid, selector: params.selector } })
        : null;
    const context = await capturePageContext(tabId);
    const padding = Math.min(Math.max(Number(params.padding ?? 0), 0), MAX_SCREENSHOT_PADDING);
    const scale = Math.min(Math.max(Number(params.scale ?? 1), 0.1), 1);
    return withDebugger(tabId, async (send) => {
        const metrics = await send("Page.getLayoutMetrics");
        const viewport = metrics.cssVisualViewport ?? metrics.visualViewport;
        const clip = target
            ? {
                // CDP's clip is in page coordinates; element_rect is in viewport ones.
                x: Math.max(0, target.x - padding) + viewport.pageX,
                y: Math.max(0, target.y - padding) + viewport.pageY,
                width: Math.min(target.width + 2 * padding, viewport.clientWidth),
                height: Math.min(target.height + 2 * padding, viewport.clientHeight),
                scale,
            }
            : { x: viewport.pageX, y: viewport.pageY, width: viewport.clientWidth, height: viewport.clientHeight, scale };
        const shot = await send("Page.captureScreenshot", { format: "png", clip, fromSurface: true });
        return {
            image: shot.data,
            via: "debugger",
            ...context,
            ...(target ? { target } : {}),
            clip,
            tabUrl: redactUrlSecrets(tab.url ?? ""),
        };
    });
}
