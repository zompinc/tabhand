// Firefox trusted input, end to end, through a real tabhand server: opens the
// trusted test page in a new window of the Firefox profile, then clicks,
// hovers, types, drags and tries a refused shortcut, and checks what the page
// saw. Exits non-zero on any failure.
//
//   node native-input.mjs <tabhand binary> [profile handle, such as b3]
//
// Without a handle it uses the first Firefox profile connected. It moves the
// real pointer and types on the real keyboard of the display it runs on.
import { spawn } from "node:child_process";

const [exe, wanted] = process.argv.slice(2);
const PAGE = "http://127.0.0.1:47123/trusted.html";
// With EXPECT_REFUSED set to an error code (run while a screen locker holds the
// keyboard), every trusted call must fail with that code and the page must see
// nothing typed.
const EXPECT_REFUSED = process.env.EXPECT_REFUSED;

const child = spawn(exe, ["--name", "native-input-e2e"], {
  stdio: ["pipe", "pipe", "inherit"],
});
let buffer = "";
const waiting = new Map();
let next = 1;
child.stdout.on("data", (chunk) => {
  buffer += chunk;
  for (let i; (i = buffer.indexOf("\n")) >= 0;) {
    const line = buffer.slice(0, i);
    buffer = buffer.slice(i + 1);
    if (line.trim()) {
      const message = JSON.parse(line);
      waiting.get(message.id)?.(message);
    }
  }
});
const rpc = (method, params) =>
  new Promise((resolve) => {
    const id = next++;
    waiting.set(id, resolve);
    child.stdin.write(
      `${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`,
    );
  });
const tool = async (name, args) => {
  const reply = await rpc("tools/call", { name, arguments: args });
  const result = reply.result ?? {};
  const s = result.structuredContent ?? {};
  return {
    error: result.isError === true,
    code: s.code ?? s.error?.code,
    text: (result.content ?? [])
      .filter((c) => c.type === "text")
      .map((c) => c.text)
      .join("\n"),
    s,
  };
};

let failures = 0;
function check(label, ok, detail) {
  console.log(`${ok ? "ok  " : "FAIL"} ${label}${ok ? "" : `: ${detail}`}`);
  if (!ok) failures += 1;
}
function finish() {
  child.kill();
  process.exit(failures === 0 ? 0 : 1);
}

await rpc("initialize", {
  protocolVersion: "2025-06-18",
  capabilities: {},
  clientInfo: { name: "e2e", version: "1" },
});
child.stdin.write(
  `${JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" })}\n`,
);

const status = await tool("status", {});
const profiles = JSON.parse(status.text).browsers ?? [];
const profile = wanted ?? profiles.find((b) => b.browser === "firefox")?.handle;
if (!profile) {
  check("a Firefox profile is connected", false, status.text);
  finish();
}
const listed = await tool("tabs_context", { browser: profile });
const anyTab = new RegExp(`${profile}t\\d+`).exec(
  JSON.stringify(listed.s),
)?.[0];
// The profile's tab only chooses the browser; the test tab gets a window of
// its own, and nothing is sent to any other tab.
const opened = await tool("tabs_create", {
  tabId: anyTab,
  newWindow: true,
  url: PAGE,
});
const tabId = opened.s?.tab?.id;
if (!tabId || tabId === anyTab) {
  check("the test tab opened", false, opened.text);
  finish();
}
console.log(`test tab ${tabId}`);

// Real input waits for the window to be in front and the user idle 5 s,
// which includes after this test's own previous input.
async function trusted(name, args) {
  const deadline = Date.now() + 90_000;
  for (;;) {
    const r = await tool(name, { tabId, trusted: true, ...args });
    const waitable = /native_input_not_front|native_input_user_active/.test(
      r.code ?? "",
    );
    if (!r.error || !waitable || Date.now() > deadline) return r;
    await new Promise((resolve) => setTimeout(resolve, 1000));
  }
}

if (EXPECT_REFUSED) {
  for (const [name, args] of [
    ["type_text", { selector: "#t", text: "secret" }],
    ["press_key", { key: "Enter" }],
    ["click", { selector: "#b" }],
  ]) {
    const r = await trusted(name, args);
    check(
      `${name} is refused while locked`,
      r.code === EXPECT_REFUSED,
      `${r.code} ${r.text}`,
    );
  }
  const page = await tool("snapshot", { tabId });
  check(
    "nothing reached the page",
    // A mouseover can be the earlier run's pointer, left where it hovered.
    !/secret|click trusted|keydown/.test(page.text),
    page.text.slice(0, 400),
  );
  await tool("close_tab", { tabId });
  finish();
}

const clicked = await trusted("click", { selector: "#b" });
check("trusted click", !clicked.error, clicked.text);
const hovered = await trusted("hover", { selector: "#hov" });
check("trusted hover", !hovered.error, hovered.text);
const typed = await trusted("type_text", {
  selector: "#t",
  text: "héllo wörld",
});
check("trusted typing", !typed.error, typed.text);
const refused = await trusted("press_key", { key: "Control+w" });
check(
  "Control+w is refused",
  refused.code === "native_key_refused",
  `${refused.code} ${refused.text}`,
);
const dragged = await trusted("drag", {
  fromSelector: "#drag",
  toSelector: "#drop",
});
check("trusted drag", !dragged.error, dragged.text);

const page = await tool("snapshot", { tabId });
// The page's <pre> log, whatever it saw first: a pointer left over the page
// by an earlier run logs a mouseover before the click.
const logged = /"tag":"pre"[^{}]*?"text":"((?:[^"\\]|\\.)*)"/.exec(
  page.text,
)?.[1];
const log = logged ? JSON.parse(`"${logged}"`) : "";
check("the page saw a trusted click", log.includes("click trusted=true"), log);
check(
  "the page saw a trusted hover with :hover",
  log.includes("mouseover trusted=true hoverCss=true"),
  log,
);
check("the page saw a trusted drop", log.includes("drop trusted=true"), log);
check(
  "the field holds the typed text",
  page.text.includes('"value":"héllo wörld"'),
  page.text.slice(0, 400),
);

await tool("close_tab", { tabId });
finish();
