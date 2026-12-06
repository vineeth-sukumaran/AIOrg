// Drives the real OmniForge window on Windows, for testing by hand or by an
// agent. It talks to the app's own WebView2 through its debugging port, so
// it needs nothing installed besides Node 22 or newer.
//
// 1. Start the app with a debugging port and its own data folders, so the
//    customer's data is not touched (PowerShell):
//
//      $env:OMNIFORGE_DATA_DIR = "$env:TEMP\omniforge-e2e\data"
//      $env:OMNIFORGE_TEST_REPOSITORY = "$env:TEMP\omniforge-e2e\remote.git"
//      $env:WEBVIEW2_USER_DATA_FOLDER = "$env:TEMP\omniforge-e2e\webview"
//      $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9333 --remote-allow-origins=*"
//      Start-Process .\target\release\omniforge.exe
//
// 2. Run steps against it. The steps are a JSON list in a file:
//
//      node tests/e2e/cdp.mjs steps.json
//
//    Each step is a list: its name, then what it needs.
//
//      ["wait", "text on the screen", seconds]   until the text is shown
//      ["gone", "text on the screen", seconds]   until the text is gone
//      ["click", "Button label", n]              the n-th enabled button with that label (n starts at 0)
//      ["clicksel", "css selector", n]           the n-th element matching the selector
//      ["type", "css selector", "text"]          replace the field's content
//      ["select", "css selector", "value"]       choose an option of a list
//      ["text", "css selector"]                  print what the element shows (the whole window if left out)
//      ["eval", "javascript"]                    print the value of an expression
//      ["shot", "name"]                          save a picture of the window as name.png
//      ["sleep", milliseconds]
//
// OMNIFORGE_TEST_REPOSITORY names a repository in a folder (make it with
// `git init --bare`). The approved plan's records go there and not to the
// repository named in setup. Never approve a plan in a test without it.
//
// Pictures go to the folder in OMNIFORGE_E2E_OUT, or the current folder.
// The app runs the customer's real tools, so tests that send messages use a
// little of their plans.

import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

const port = process.env.OMNIFORGE_CDP_PORT ?? "9333";
const out = process.env.OMNIFORGE_E2E_OUT ?? ".";
// Windows PowerShell likes to start a text file with a byte-order mark.
const steps = JSON.parse(readFileSync(process.argv[2], "utf8").replace(/^\uFEFF/, ""));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function connect() {
  const deadline = Date.now() + 30_000;
  for (;;) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      const page = targets.find((t) => t.type === "page" && !t.url.startsWith("devtools:"));
      if (page) return page.webSocketDebuggerUrl;
    } catch {
      // The app is still starting.
    }
    if (Date.now() > deadline) throw new Error(`no app window on port ${port}`);
    await sleep(500);
  }
}

const socket = new WebSocket(await connect());
await new Promise((resolve, reject) => {
  socket.onopen = resolve;
  socket.onerror = () => reject(new Error("could not connect to the app window"));
});

let lastId = 0;
const waiting = new Map();
socket.onmessage = (event) => {
  const message = JSON.parse(event.data);
  const pending = waiting.get(message.id);
  if (!pending) return;
  waiting.delete(message.id);
  if (message.error) pending.reject(new Error(message.error.message));
  else pending.resolve(message.result);
};
const send = (method, params = {}) =>
  new Promise((resolve, reject) => {
    const id = ++lastId;
    waiting.set(id, { resolve, reject });
    socket.send(JSON.stringify({ id, method, params }));
  });

/** Runs an expression in the window and returns its value. */
async function evaluate(expression) {
  const r = await send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (r.exceptionDetails) {
    throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  }
  return r.result.value;
}

const q = (value) => JSON.stringify(value);
const shown = (selector = "body") =>
  evaluate(`(() => {
    const el = document.querySelector(${q(selector)});
    return el ? el.innerText.split("\\n").map((l) => l.trim()).filter(Boolean).join("\\n") : null;
  })()`);

async function until(check, seconds, what) {
  const deadline = Date.now() + seconds * 1000;
  for (;;) {
    if (await check()) return;
    if (Date.now() > deadline) throw new Error(`timed out after ${seconds}s: ${what}`);
    await sleep(300);
  }
}

const actions = {
  wait: (text, seconds = 15) =>
    until(async () => ((await shown()) ?? "").includes(text), seconds, `waiting for "${text}"`),
  gone: (text, seconds = 15) =>
    until(async () => !((await shown()) ?? "").includes(text), seconds, `waiting for "${text}" to go`),
  click: async (label, n = 0) => {
    const done = await evaluate(`(() => {
      const norm = (s) => s.replace(/\\s+/g, " ").trim();
      const el = [...document.querySelectorAll("button")]
        .filter((b) => norm(b.innerText) === ${q(label)} && !b.disabled)[${n}];
      if (!el) return false;
      el.scrollIntoView({ block: "center" });
      el.click();
      return true;
    })()`);
    if (!done) throw new Error(`no enabled button "${label}" (number ${n})`);
  },
  clicksel: async (selector, n = 0) => {
    const done = await evaluate(`(() => {
      const el = document.querySelectorAll(${q(selector)})[${n}];
      if (!el) return false;
      el.scrollIntoView({ block: "center" });
      el.click();
      return true;
    })()`);
    if (!done) throw new Error(`nothing matches ${selector} (number ${n})`);
  },
  type: async (selector, text) => {
    const found = await evaluate(`(() => {
      const el = document.querySelector(${q(selector)});
      if (!el) return false;
      el.scrollIntoView({ block: "center" });
      el.focus();
      if (el.select) el.select();
      return true;
    })()`);
    if (!found) throw new Error(`nothing matches ${selector}`);
    await send("Input.insertText", { text });
  },
  select: async (selector, value) => {
    const chosen = await evaluate(`(() => {
      const el = document.querySelector(${q(selector)});
      if (!el) return null;
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(el, ${q(value)});
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return el.value;
    })()`);
    if (chosen !== value) throw new Error(`could not choose "${value}" in ${selector}`);
  },
  text: async (selector) => console.log((await shown(selector)) ?? `(nothing matches ${selector})`),
  eval: async (expression) => console.log(JSON.stringify(await evaluate(expression), null, 1)),
  shot: async (name) => {
    const { data } = await send("Page.captureScreenshot", { format: "png" });
    mkdirSync(out, { recursive: true });
    writeFileSync(join(out, `${name}.png`), Buffer.from(data, "base64"));
  },
  sleep: (ms) => sleep(ms),
};

let failed = false;
for (const [name, ...args] of steps) {
  const action = actions[name];
  if (!action) {
    console.error(`unknown step "${name}"`);
    failed = true;
    break;
  }
  try {
    console.log(`> ${name} ${args.map((a) => q(a)).join(" ")}`.slice(0, 200));
    await action(...args);
  } catch (error) {
    failed = true;
    console.error(`FAILED: ${error.message}`);
    console.error("--- the window shows:");
    console.error((await shown().catch(() => null)) ?? "(could not read the window)");
    break;
  }
}
socket.close();
process.exit(failed ? 1 : 0);
