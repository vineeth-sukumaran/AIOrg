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
  Event,
  Plan,
  Comparison,
  ProcessView,
  TestResult,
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
    install_command: null,
    install_page: "https://code.claude.com/docs/en/setup",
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
    install_command: null,
    install_page: "https://developers.openai.com/codex",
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
    install_command: null,
    install_page: "https://antigravity.google/download",
  },
  {
    id: "OpenCode",
    name: "OpenCode",
    vendor: "open source, for the services you add",
    command: "opencode",
    installed: false,
    path: null,
    found_in: null,
    version: null,
    install_hint:
      "Install OpenCode, for example with: npm install -g opencode-ai. It needs no account.",
    sign_in_command: null,
    install_command: "npm install -g opencode-ai",
    install_page: "https://opencode.ai/docs",
  },
];

let setup: SetupState = {
  plans: tools.map((t) => ({
    tool: t.id,
    enabled: ready && (t.id === "ClaudeCode" || t.id === "Codex"),
    share_percent: 50,
    preferred: ready && t.id === "Codex",
  })),
  services: [],
  profiles: [],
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
  OpenCode: 0,
  Other: 0,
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

/** The last search for the strongest model in this preview. */
let compared: Comparison | null = null;

/** Entrance tests taken in this preview. */
let tested: TestResult[] = [];

/** The sample plan, once drafted. */
let plan: Plan | null = null;
/** What the sample product owner is doing right now. */
let ownerWork: string | null = null;
const activity: Event[] = [];
const recruited: SeatView[] = [];

const note = (text: string) => activity.unshift({ at: now(), seat: null, text });

function samplePlan(version: number, changes: string | null): Plan {
  return {
    version,
    summary:
      "A to-do list for the command line, for one person on one PC. This is a sample plan." +
      (changes ? ` It takes in what you asked for: ${changes}` : ""),
    industry: {
      name: "General software",
      why: "A personal tool that handles no money, health data or safety function.",
      standards: [],
      rigour: "Ordinary care: every acceptance example has a test that passes.",
      extra_roles: [],
      extra_evidence: [],
    },
    features: [
      {
        id: "F-001",
        name: "Add a task",
        description: "Save a task with a short text.",
        examples: [
          { id: "F-001-A1", text: "todo add \"buy milk\" answers Added 1: buy milk" },
          { id: "F-001-A2", text: "todo add with no text answers that a text is needed" },
        ],
        last_example_number: 2,
      },
      {
        id: "F-002",
        name: "List tasks",
        description: "Show the open tasks, oldest first.",
        examples: [{ id: "F-002-A1", text: "After the add above, todo list shows 1 buy milk" }],
        last_example_number: 1,
      },
      {
        id: "F-003",
        name: "Mark a task done",
        description: "A done task leaves the list.",
        examples: [{ id: "F-003-A1", text: "todo done 1, then todo list shows no tasks" }],
        last_example_number: 1,
      },
    ],
    rollout: [{ features: ["F-001", "F-002"] }, { features: ["F-003"] }],
    rules: ["Tasks are kept in one file in the user's home folder.", "No network access."],
    open_questions: ["Should done tasks be kept so they can be shown later?"],
    approved: {},
    drafted_at: now(),
    drafted_by: "sample data",
    saved: null,
    last_feature_number: 3,
  };
}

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
            recruited_by: null,
            working_on: ownerWork,
          },
          ...recruited,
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
    activity: structuredClone(activity),
    industry: plan?.approved.Rules ? structuredClone(plan.industry) : null,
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
  entranceTest: async (tool, model) => {
    await wait(1800);
    const names = [
      "Answers in the form asked for",
      "Puts tasks that depend on each other in order",
      "Tells examples that can be checked from vague ones",
      "Reads a small program correctly",
      "Works out a schedule",
      "Keeps to a word limit",
      "Plans only what was asked for",
      "Gives examples with real values",
    ];
    const result: TestResult = {
      tool,
      model,
      answered_by: model ?? "sample-default",
      at: now(),
      passed: true,
      checks: names.map((name, i) => ({ name, passed: i !== 4 })),
      seconds: 1.8,
      usage: { input_tokens: 5600, output_tokens: 310, cached_input_tokens: 4100 },
      problem: null,
      needs_update: false,
    };
    tested = tested.filter((r) => !(r.tool === tool && r.model === model));
    tested.push(result);
    return structuredClone(result);
  },
  entranceResults: async () => structuredClone(tested),
  findStrongest: async (tool, model) => {
    await wait(2500);
    const usage = { input_tokens: 9000, output_tokens: 700, cached_input_tokens: 4000 };
    compared = {
      at: now(),
      searched_by: model ? `${tool}, ${model}` : tool,
      task: "A sample task. In the desktop app the searching model writes a new one each time.",
      guide: ["Names the goal", "Gives checkable examples", "Orders the work", "Names a risk", "Stays in scope"],
      contenders: [
        { tool: "ClaudeCode", model: "sample-large", name: "Sample Large", why: "Listed as the maker's most capable model.", source: "https://example.com/models", passed_test: true, points: 4, note: "Clear, misses one risk.", seconds: 41, usage, problem: null },
        { tool: "Codex", model: "standin-deep", name: "Standin Deep", why: "The maker's flagship.", source: "https://example.com/flagship", passed_test: true, points: 5, note: "Meets every point.", seconds: 58, usage, problem: null },
      ],
      proposed: 1,
      missing: [{ maker: "Sample Maker", model: "Sample Giant", why: "None of your tools lists it." }],
    };
    for (const c of compared.contenders) {
      tested = tested.filter((r) => !(r.tool === c.tool && r.model === c.model));
      tested.push({ tool: c.tool, model: c.model, answered_by: c.model, at: now(), passed: true, checks: [], seconds: 2, usage, problem: null, needs_update: false });
    }
    return structuredClone(compared);
  },
  strongest: async () => structuredClone(compared),
  profilePropose: async (command) => {
    await wait(1500);
    return {
      id: command.toLowerCase().replace(/[^a-z0-9]+/g, "_") || "tool",
      name: command,
      command,
      args: ["run", "--format", "json"],
      model_args: ["--model", "{model}"],
      prompt: "Stdin",
      output: { Json: { answer: "result" } },
      models: [],
    };
  },
  profileCheck: async () => {
    await wait(900);
    return { tool: "Other", answered: true, message: "READY", model: null, usage: { input_tokens: 0, output_tokens: 0, cached_input_tokens: 0 } };
  },
  keyState: async () => ({ in_app: true, saved: true }),
  openKeyEntry: async () => ({ steps: "A window opens. Paste the key there and press Enter." }),
  openInstall: async (tool) => ({
    steps: `A window opens and installs ${tool}. When it has finished, close it and choose Look again.`,
  }),
  updates: async () => [
    {
      id: "ClaudeCode",
      name: "Claude Code",
      installed: "1.0.0",
      latest: "1.2.0",
      newer: true,
      command: "claude update",
      note: null,
    },
    {
      id: "Codex",
      name: "Codex",
      installed: "0.9.0",
      latest: "0.9.0",
      newer: false,
      command: "npm install -g sample-codex@latest",
      note: null,
    },
  ],
  openToolUpdate: async () => ({
    steps: "A window opens and updates the tool. When it has finished, press a key in the window to close it.",
  }),
  updateWindowOpen: async () => false,
  profileCommand: async (command) => `/usr/bin/${command}`,
  knownTools: async () => [
    {
      id: "sample",
      name: "Sample Agent",
      maker: "Sample Maker",
      command: "sample-agent",
      path: null,
      version: null,
      apps: ["Sample Desktop 1.0"],
      install_command: "npm install -g sample-agent",
      page: "https://example.com/sample-agent",
    },
  ],
  openKnown: async () => ({
    steps: "A window opens. When it has finished, press a key in the window to close it.",
  }),
  knownWindowOpen: async () => false,
  openUpdate: async (tool) => ({
    steps: `A window opens and ${tool} updates itself. When it has finished, press a key in the window to close it.`,
  }),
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
  plan: async () => structuredClone(plan),
  planDraft: async (changes) => {
    if (chat.turns.length === 0 && !plan) {
      throw "tell the product owner what you want to build first";
    }
    ownerWork = changes ? "Redrafting the plan" : "Drafting the plan";
    await wait(2500);
    ownerWork = null;
    plan = samplePlan((plan?.version ?? 0) + 1, changes);
    note(`The product owner drafted plan version ${plan.version}`);
    return structuredClone(plan);
  },
  planApprove: async (part) => {
    if (!plan) throw "a plan to approve was not found";
    await wait(200);
    if (!plan.approved[part]) {
      plan.approved[part] = now();
      note(`You approved: ${part.toLowerCase()}`);
    }
    if (plan.approved.Examples && plan.approved.Rollout && plan.approved.Rules && !plan.saved) {
      plan.saved = { commit: "sample1", on_github: true, problem: null };
      note(`Plan version ${plan.version} was saved to the repository`);
      const seat = (role: SeatView["role"], role_title: string, scope: string, work: string[]) => {
        recruited.push({
          id: `seat-sample-${recruited.length + 1}`,
          role,
          role_title,
          work,
          scope,
          state: "Active",
          standing: false,
          tool: null,
          model: null,
          recruited_by: "seat-sample-po",
          working_on: null,
        });
        note(`The product owner recruited the ${role_title.toLowerCase()} for ${scope}`);
      };
      seat("SystemArchitect", "System architect", "product", ["System architecture"]);
      for (const id of plan.rollout[0].features) {
        const feature = plan.features.find((f) => f.id === id);
        if (feature) {
          seat("FeatureOwner", "Feature owner", `${feature.id} ${feature.name}`, [
            "System requirements",
          ]);
        }
      }
    }
    return structuredClone(plan);
  },
  planSave: async () => {
    if (!plan) throw "a plan to save was not found";
    return structuredClone(plan);
  },
  chatSend: async (message) => {
    ownerWork = "Answering the customer";
    await wait(1200);
    ownerWork = null;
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
