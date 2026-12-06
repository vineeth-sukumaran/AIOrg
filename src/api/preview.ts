// Sample data for working on screens in a plain browser (`npm run dev`).
// The desktop app never uses this file: it talks to the real engine.
//
// Add `?stage=fresh` to the address to start before setup, or
// `?stage=ready` to start after it. The default is `fresh`.

import type {
  Api,
  ChangeRequest,
  Chat,
  Discovery,
  ProcessView,
  SeatView,
  SetupState,
  SetupView,
  Snapshot,
  ToolId,
  ToolInfo,
} from "./types";

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const now = () => Math.floor(Date.now() / 1000);
const ready =
  new URLSearchParams(window.location.search).get("stage") === "ready";

const tools: ToolInfo[] = [
  {
    id: "ClaudeCode",
    name: "Claude Code",
    vendor: "Anthropic, on your Claude plan",
    command: "claude",
    installed: true,
    path: "/usr/local/bin/claude",
    found_in: null,
    version: "0.0.0 (sample)",
    install_hint: "Install Claude Code, run claude once and sign in.",
    sign_in_command: "claude auth login --claudeai",
  },
  {
    id: "Codex",
    name: "Codex",
    vendor: "OpenAI, on your ChatGPT plan",
    command: "codex",
    installed: true,
    path: "/home/sample/.vscode/extensions/openai.chatgpt-0.0.0/bin/linux-x86_64/codex",
    found_in: "inside the ChatGPT extension for VS Code",
    version: "0.0.0 (sample)",
    install_hint:
      "Install the Codex command-line tool or the ChatGPT extension for your editor, and sign in.",
    sign_in_command: '"/home/sample/.vscode/extensions/openai.chatgpt-0.0.0/bin/linux-x86_64/codex" login',
  },
  {
    id: "Antigravity",
    name: "Antigravity",
    vendor: "Google, for Gemini models",
    command: "agy",
    installed: false,
    path: null,
    found_in: null,
    version: null,
    install_hint:
      "Install the Antigravity command-line tool (agy), run it once and sign in with Google.",
    sign_in_command: null,
  },
];

let setup: SetupState = {
  plans: tools.map((t) => ({
    tool: t.id,
    enabled: ready && (t.id === "ClaudeCode" || t.id === "Codex"),
    share_percent: 50,
    preferred: ready && t.id === "Codex",
  })),
  repository: ready ? "https://github.com/sample/product" : null,
  workspace: ready ? "/home/sample/product" : null,
  product_owner: ready ? { tool: "ClaudeCode", model: null } : null,
  completed: ready,
};

const chat: Chat = {
  turns: ready
    ? [
        {
          speaker: "Customer",
          text: "I want a desktop notes app that syncs between my laptop and phone.",
          at: now() - 900,
          tool: null,
          usage: null,
        },
        {
          speaker: "ProductOwner",
          text: "Understood. Three questions before I propose features:\n\n1. Should notes work **without an internet connection** and sync later?\n2. Text only, or also images and files?\n3. Is this for you alone, or will others share notes with you?\n\n### What I assume so far\n- One account, signed in on both devices.\n- A note is saved the moment you stop typing, for example `Buy milk`.",
          at: now() - 860,
          tool: "ClaudeCode",
          usage: { input_tokens: 5200, output_tokens: 140, cached_input_tokens: 4100 },
        },
      ]
    : [],
};

const changes: ChangeRequest[] = ready
  ? [
      {
        id: "cr-sample-1",
        text: "Add search across all notes.",
        urgency: "Backlog",
        status: "New",
        created_at: now() - 400,
      },
    ]
  : [];

/** In a fresh preview Claude Code is signed out, to show the sign-in guide. */
let claudeSignedIn = ready;

/** What the sample tools "report" about themselves. */
function sampleDiscovery(tool: ToolId): Discovery {
  const base: Discovery = {
    tool,
    at: now(),
    signed_in: true,
    plan: null,
    credits: null,
    models: [],
    limits: [],
    not_reported: [],
    problem: null,
  };
  if (tool === "ClaudeCode")
    return {
      ...base,
      signed_in: claudeSignedIn,
      plan: claudeSignedIn ? "sample-plan" : null,
      not_reported: [
        "its list of models (its help names short forms such as opus and sonnet)",
        "how much of the plan is left",
      ],
    };
  if (tool === "Codex")
    return {
      ...base,
      plan: "sample-plan",
      credits: 75000,
      limits: [{ name: "Weekly", remaining_percent: 92, resets_at: now() + 5 * 86400 }],
      models: [
        {
          id: "sample-fast",
          name: "Sample Fast",
          description: "Fast, go-to model for everyday work.",
          is_default: true,
        },
        {
          id: "sample-deep",
          name: "Sample Deep",
          description: "Most capable model for complex work.",
          is_default: false,
        },
      ],
    };
  return { ...base, signed_in: null, problem: "Antigravity is not installed on this PC" };
}

const discovered: Partial<Record<ToolId, Discovery>> = ready
  ? { ClaudeCode: sampleDiscovery("ClaudeCode"), Codex: sampleDiscovery("Codex") }
  : {};

const sessions: Record<ToolId, number> = {
  ClaudeCode: ready ? 1 : 0,
  Codex: 0,
  Antigravity: 0,
};

function problems(s: SetupState): string[] {
  const out: string[] = [];
  const enabled = s.plans.filter((p) => p.enabled);
  if (enabled.length === 0) out.push("Choose at least one AI subscription.");
  if (!s.repository?.trim()) out.push("Enter the GitHub repository.");
  if (!s.workspace?.trim()) out.push("Choose the workspace folder.");
  if (!s.product_owner) out.push("Choose the tool for the product owner.");
  else if (!enabled.some((p) => p.tool === s.product_owner?.tool))
    out.push(
      "The product owner uses a tool that is not among the chosen subscriptions.",
    );
  return out;
}

const view = (): SetupView => ({
  state: structuredClone(setup),
  problems: problems(setup),
});

const V: Array<[string, string, ProcessView["side"], ProcessView["scope"], string, string | null]> = [
  ["needs", "Customer needs", "Left", "Product", "Product owner", null],
  ["system-requirements", "System requirements", "Left", "Feature", "Feature owner", "system-test"],
  ["system-architecture", "System architecture", "Left", "Product", "System architect", "system-integration"],
  ["software-requirements", "Software requirements", "Left", "SoftwareSystem", "Software architect", "software-test"],
  ["software-architecture", "Software architecture", "Left", "SoftwareSystem", "Software architect", "software-integration"],
  ["construction", "Design and code", "Left", "Component", "Developer", "unit-verification"],
  ["unit-verification", "Unit verification", "Right", "Component", "Verifier", null],
  ["software-integration", "Software integration", "Right", "SoftwareSystem", "Software integration tester", null],
  ["software-test", "Software test", "Right", "SoftwareSystem", "Software tester", null],
  ["system-integration", "System integration", "Right", "Product", "System integration tester", null],
  ["system-test", "System test", "Right", "Feature", "Feature tester", null],
];

function snapshot(): Snapshot {
  const seats: SeatView[] =
    setup.completed && setup.product_owner
      ? [
          {
            id: "seat-sample-po",
            role: "ProductOwner",
            role_title: "Product owner",
            work: ["Customer needs", "Planning", "Change requests"],
            scope: "product",
            state: "Active",
            standing: true,
            tool: setup.product_owner.tool,
            model: setup.product_owner.model,
          },
        ]
      : [];
  return {
    setup_completed: setup.completed,
    repository: setup.repository,
    workspace: setup.workspace,
    seats,
    processes: V.map(([key, title, side, scope, role_title, verified_by]) => ({
      key,
      title,
      side,
      scope,
      role_title,
      verified_by,
      active_seats: key === "needs" ? seats.length : 0,
      queued: 0,
      in_progress: 0,
      done: 0,
      failed: 0,
    })),
    work: { queued: 0, running: 0, verifying: 0, merged: 0, failed: 0 },
    change_requests: structuredClone(changes),
    usage: setup.plans
      .filter((p) => p.enabled)
      .map((p) => ({
        tool: p.tool,
        name: tools.find((t) => t.id === p.tool)?.name ?? p.tool,
        discovery: discovered[p.tool] ?? null,
        share_percent: p.share_percent,
        preferred: p.preferred,
        sessions: sessions[p.tool],
        usage: {
          input_tokens: sessions[p.tool] * 5200,
          output_tokens: sessions[p.tool] * 140,
          cached_input_tokens: sessions[p.tool] * 4100,
        },
      })),
  };
}

export const preview: Api = {
  appInfo: async () => ({ version: "preview", data_dir: "(sample data)" }),
  detectTools: async () => {
    await wait(350);
    return structuredClone(tools);
  },
  loadSetup: async () => view(),
  saveSetup: async (state) => {
    const wasCompleted = setup.completed;
    setup = structuredClone(state);
    setup.completed = wasCompleted && problems(setup).length === 0;
    return view();
  },
  finishSetup: async () => {
    const open = problems(setup);
    if (open.length > 0) throw `setup is not finished: ${open.join(" ")}`;
    setup.completed = true;
    return view();
  },
  gitInfo: async () => ({ installed: true, version: "0.0.0 (sample)" }),
  newRepositoryLink: async (product) => {
    const name = product.trim().replace(/[^A-Za-z0-9._-]+/g, "-").replace(/^[-.]+|[-.]+$/g, "");
    if (!name) throw "give the product a name with letters or numbers first";
    return {
      name,
      url: `https://github.com/new?name=${name}&owner=@me&visibility=private`,
    };
  },
  checkRepository: async (url) => {
    await wait(500);
    const m = url.trim().match(/github\.com\/([\w-]+)\/([\w.-]+)/);
    if (!m)
      return {
        reachable: false,
        message:
          "This is not the address of a GitHub repository. It looks like https://github.com/your-name/your-product.",
        address: null,
        empty: false,
        problem: "NotAnAddress",
      };
    return {
      reachable: true,
      message: `Connected to ${m[1]}/${m[2]}. It is empty and ready.`,
      address: `https://github.com/${m[1]}/${m[2]}`,
      empty: true,
      problem: null,
    };
  },
  probeTool: async (tool) => {
    await wait(900);
    const info = tools.find((t) => t.id === tool);
    if (!info?.installed)
      return {
        tool,
        answered: false,
        message: `${info?.name ?? tool} is not installed on this PC`,
        model: null,
        usage: { input_tokens: 0, output_tokens: 0, cached_input_tokens: 0 },
      };
    sessions[tool] += 1;
    return {
      tool,
      answered: true,
      message: "READY",
      model: tool === "ClaudeCode" ? "sample-model" : null,
      usage: { input_tokens: 5200, output_tokens: 4, cached_input_tokens: 4100 },
    };
  },
  openSignIn: async (tool) => {
    await wait(300);
    if (tool === "ClaudeCode") claudeSignedIn = true;
    return {
      tool,
      steps:
        "A window opens and your browser shows the sign-in. Approve it there, then press a key in the window to close it.",
    };
  },
  discoverTool: async (tool) => {
    await wait(600);
    discovered[tool] = sampleDiscovery(tool);
    return structuredClone(discovered[tool]);
  },
  discoveries: async () => Object.values(discovered).map((d) => structuredClone(d)),
  snapshot: async () => snapshot(),
  chatHistory: async () => structuredClone(chat),
  chatSend: async (message) => {
    await wait(1200);
    const tool = setup.product_owner?.tool ?? "ClaudeCode";
    chat.turns.push({
      speaker: "Customer",
      text: message,
      at: now(),
      tool: null,
      usage: null,
    });
    const turn = {
      speaker: "ProductOwner" as const,
      text: "This is a sample answer. In the desktop app, your product owner answers here through your own subscription.",
      at: now(),
      tool,
      usage: { input_tokens: 5400, output_tokens: 32, cached_input_tokens: 4100 },
    };
    chat.turns.push(turn);
    sessions[tool] += 1;
    return structuredClone(turn);
  },
  addChangeRequest: async (text, urgency) => {
    if (!text.trim()) throw "a change request needs a description";
    const cr: ChangeRequest = {
      id: `cr-sample-${changes.length + 1}`,
      text: text.trim(),
      urgency,
      status: "New",
      created_at: now(),
    };
    changes.push(cr);
    return structuredClone(cr);
  },
  pickFolder: async () => "/home/sample/product",
  openExternal: async (url) => {
    window.open(url, "_blank", "noopener");
  },
};
