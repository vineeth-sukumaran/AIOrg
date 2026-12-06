// The data the engine sends to the window. Field names match the Rust
// types in crates/engine exactly; keep the two in step.

/**
 * "Other" is a tool the app knows only through a profile the customer
 * accepted; which one is named with the model.
 */
export type ToolId = "ClaudeCode" | "Codex" | "Antigravity" | "OpenCode" | "Other";

/** The tools that can reach a model service the customer added. */
export const CARRIERS: ToolId[] = ["Codex", "OpenCode"];

export interface ToolInfo {
  id: ToolId;
  name: string;
  vendor: string;
  command: string;
  installed: boolean;
  path: string | null;
  /** Where the tool was found when it is not on the PATH, in words. */
  found_in: string | null;
  version: string | null;
  /** What to do when the tool is not on this PC. */
  install_hint: string;
  /** The tool's own sign-in command, as it would be typed. */
  sign_in_command: string | null;
  /** The maker's install command, when the app can run it on this PC. */
  install_command: string | null;
  /** The maker's own page on installing the tool. */
  install_page: string;
}

/** A sign-in window that was opened. */
export interface SignIn {
  tool: ToolId;
  /** What to do in the window. */
  steps: string;
}

export interface PlanSetup {
  tool: ToolId;
  enabled: boolean;
  share_percent: number;
  preferred: boolean;
}

export interface ProductOwnerChoice {
  tool: ToolId;
  model: string | null;
}

/** Whether a service's key exists. The app never knows the key itself. */
export interface KeyState {
  /** Set for this app, so a tool it starts can read it. */
  in_app: boolean;
  /** Saved for the customer's account; the app must be reopened to use it. */
  saved: boolean;
}

/** A window that was opened for the customer, with what to do in it. */
export interface Opened {
  steps: string;
}

/** How an account is paid for. */
export type Billing = "Local" | "Subscription" | "PrepaidCredits" | "PayPerUse";

/** What a service charges for a million tokens. */
export interface Price {
  input_per_million: number;
  output_per_million: number;
  cached_input_per_million: number | null;
  currency: string;
  basis: "PriceList" | "Entered";
}

/**
 * A model service the customer added that has no tool of its own. Codex
 * reaches it. The app keeps the name of the variable with the key, never
 * the key.
 */
export interface Service {
  id: string;
  name: string;
  base_url: string;
  key_variable: string | null;
  models: string[];
  billing: Billing;
  price: Price | null;
}

/** Where the answer is in what a profile tool prints. */
export type ProfileOutput =
  | "Text"
  | { Json: { answer: string } }
  | { JsonLines: { field: string | null; value: string | null; answer: string } };

/** How to run a command-line tool the app has no built-in knowledge of. */
export interface Profile {
  id: string;
  name: string;
  command: string;
  args: string[];
  model_args: string[];
  prompt: "Stdin" | "Argument";
  output: ProfileOutput;
  models: string[];
}

export interface SetupState {
  plans: PlanSetup[];
  services: Service[];
  profiles: Profile[];
  repository: string | null;
  workspace: string | null;
  product_owner: ProductOwnerChoice | null;
  completed: boolean;
}

export interface SetupView {
  state: SetupState;
  problems: string[];
}

export type CheckProblem =
  | "NotAnAddress"
  | "GitMissing"
  | "NotFound"
  | "SignIn"
  | "Network"
  | "Other";

export interface RepositoryCheck {
  reachable: boolean;
  message: string;
  /** The address in the form the app stores, when it could be read. */
  address: string | null;
  /** True when the repository has nothing in it yet. */
  empty: boolean;
  problem: CheckProblem | null;
}

export interface GitInfo {
  installed: boolean;
  version: string | null;
}

/** A link to GitHub's own page for creating a repository, filled in. */
export interface NewRepositoryLink {
  name: string;
  url: string;
}

export interface Usage {
  input_tokens: number;
  output_tokens: number;
  cached_input_tokens: number;
}

export interface ModelInfo {
  /** The name the tool accepts for its model option. */
  id: string;
  name: string;
  description: string | null;
  is_default: boolean;
}

/** One usage limit of a plan, as the tool reports it. */
export interface Limit {
  name: string;
  remaining_percent: number | null;
  /** Seconds since 1970. */
  resets_at: number | null;
}

/** What a tool says about itself. Nothing in it is typed in or assumed. */
export interface Discovery {
  tool: ToolId;
  at: number;
  /** null when the tool does not say without running a session. */
  signed_in: boolean | null;
  plan: string | null;
  credits: number | null;
  models: ModelInfo[];
  limits: Limit[];
  not_reported: string[];
  problem: string | null;
}

/** One thing the entrance test looked at. */
export interface Check {
  name: string;
  passed: boolean;
}

/** How a model did in the entrance test for the product owner seat. */
export interface TestResult {
  tool: ToolId;
  /** The model asked for; null means the tool's own choice. */
  model: string | null;
  /** The model the tool says it used, when it says. */
  answered_by: string | null;
  at: number;
  passed: boolean;
  checks: Check[];
  seconds: number;
  usage: Usage;
  /** Why there is no answer to score, when the tool gave none. */
  problem: string | null;
  /** True when the tool said it is too old for the model. */
  needs_update: boolean;
}

/** What the app knows about one tool's version. */
export interface Update {
  /** A built-in tool's id ("ClaudeCode") or a known tool's ("grok"). */
  id: string;
  name: string;
  installed: string | null;
  /** The newest version its maker publishes, when that could be asked. */
  latest: string | null;
  newer: boolean;
  /** What one click runs, as the customer would type it. */
  command: string | null;
  /** What the command means for this tool, or why there is none. */
  note: string | null;
}

/** A tool the app knows by name, as it stands on this PC. */
export interface KnownTool {
  id: string;
  name: string;
  maker: string;
  command: string;
  /** Where the command is, when it is on this PC. */
  path: string | null;
  version: string | null;
  /** Installed desktop programs of the same maker; not the tool itself. */
  apps: string[];
  /** The command that installs it, if this PC has what it needs. */
  install_command: string | null;
  page: string;
}

export type KnownAction = "Install" | "SignIn" | "Update";

/** One model in the search for the strongest. */
export interface Contender {
  tool: ToolId;
  model: string;
  name: string;
  /** Why the searching model chose it, in its words. */
  why: string;
  /** The page the searching model read. */
  source: string | null;
  passed_test: boolean;
  /** Guide points met in the blind comparison. */
  points: number | null;
  note: string | null;
  seconds: number | null;
  usage: Usage | null;
  problem: string | null;
}

/** The result of one search and blind comparison. */
export interface Comparison {
  at: number;
  searched_by: string;
  task: string | null;
  guide: string[];
  contenders: Contender[];
  /** Position of the proposed model among the contenders. */
  proposed: number | null;
  /** Makers' strongest models that no tool the customer has offers. */
  missing: { maker: string; model: string; why: string }[];
}

export interface ProbeResult {
  tool: ToolId;
  answered: boolean;
  message: string;
  model: string | null;
  usage: Usage;
}

export type Speaker = "Customer" | "ProductOwner";

export interface ChatTurn {
  speaker: Speaker;
  text: string;
  at: number;
  tool: ToolId | null;
  usage: Usage | null;
}

export interface Chat {
  turns: ChatTurn[];
}

/** One concrete case the customer can check a feature against. */
export interface Example {
  id: string;
  text: string;
}

export interface Feature {
  id: string;
  name: string;
  description: string;
  examples: Example[];
  /** The highest example number this feature ever gave out. */
  last_example_number: number;
}

/** Features built at the same time. Stages follow each other in order. */
export interface Stage {
  features: string[];
}

export interface ExtraRole {
  title: string;
  why: string;
}

/** What the product's industry adds: the product owner's proposal. */
export interface Industry {
  name: string;
  why: string;
  standards: string[];
  rigour: string;
  extra_roles: ExtraRole[];
  extra_evidence: string[];
}

/** The three things the customer approves. */
export type Part = "Examples" | "Rollout" | "Rules";

/** Where the approved plan was saved. */
export interface Saved {
  /** Empty when nothing could be saved. */
  commit: string;
  on_github: boolean;
  problem: string | null;
}

export interface Plan {
  version: number;
  summary: string;
  industry: Industry;
  features: Feature[];
  rollout: Stage[];
  rules: string[];
  open_questions: string[];
  /** When each part was approved, in seconds since 1970. */
  approved: Partial<Record<Part, number>>;
  drafted_at: number;
  drafted_by: string;
  saved: Saved | null;
  /** The highest feature number any version of the plan gave out. */
  last_feature_number: number;
}

/** Something that happened in the organisation. */
export interface Event {
  at: number;
  seat: string | null;
  text: string;
}

export type Urgency = "Immediate" | "Backlog";
export type ChangeStatus = "New" | "Planned" | "Done" | "Rejected";

export interface ChangeRequest {
  id: string;
  text: string;
  urgency: Urgency;
  status: ChangeStatus;
  created_at: number;
}

export type Side = "Left" | "Right" | "Support";
export type Scope = "Product" | "Feature" | "SoftwareSystem" | "Component";
export type SeatState = "Active" | "Dormant";

export interface SeatView {
  id: string;
  role: string;
  role_title: string;
  /** The levels of work this seat performs, by their shown names. */
  work: string[];
  scope: string;
  state: SeatState;
  standing: boolean;
  tool: ToolId | null;
  model: string | null;
  /** The seat that recruited this one; null for the product owner. */
  recruited_by: string | null;
  /** What the seat is doing right now, if it is working. */
  working_on: string | null;
}

export interface ProcessView {
  /** A short fixed name for the level. Never shown. */
  key: string;
  title: string;
  side: Side;
  scope: Scope;
  role_title: string;
  verified_by: string | null;
  active_seats: number;
  queued: number;
  in_progress: number;
  done: number;
  failed: number;
}

export interface WorkCounts {
  queued: number;
  running: number;
  verifying: number;
  merged: number;
  failed: number;
}

export interface ToolUsageView {
  tool: ToolId;
  name: string;
  share_percent: number;
  preferred: boolean;
  sessions: number;
  usage: Usage;
  discovery: Discovery | null;
}

export interface Snapshot {
  setup_completed: boolean;
  repository: string | null;
  workspace: string | null;
  seats: SeatView[];
  processes: ProcessView[];
  work: WorkCounts;
  change_requests: ChangeRequest[];
  usage: ToolUsageView[];
  /** The latest events, newest first. */
  activity: Event[];
  /** What the industry adds, once the customer approved it. */
  industry: Industry | null;
}

export interface AppInfo {
  version: string;
  data_dir: string;
}

/** Everything the window can ask the engine to do. */
export interface Api {
  appInfo(): Promise<AppInfo>;
  detectTools(): Promise<ToolInfo[]>;
  loadSetup(): Promise<SetupView>;
  saveSetup(state: SetupState): Promise<SetupView>;
  finishSetup(): Promise<SetupView>;
  gitInfo(): Promise<GitInfo>;
  newRepositoryLink(product: string): Promise<NewRepositoryLink>;
  checkRepository(address: string): Promise<RepositoryCheck>;
  probeTool(tool: ToolId, model: string | null): Promise<ProbeResult>;
  /** Whether the variable holding a service's key exists. */
  keyState(variable: string): Promise<KeyState>;
  /** Opens a window where the customer enters a service's key. */
  openKeyEntry(variable: string, service: string): Promise<Opened>;
  /** Opens a window that installs a tool with its maker's command. */
  openInstall(tool: ToolId): Promise<Opened>;
  /** Opens a window that runs a tool's own update. */
  openUpdate(tool: ToolId): Promise<Opened>;
  /**
   * Every tool on this PC with its version, the newest one its maker
   * publishes and how it is updated. Takes a few seconds.
   */
  updates(): Promise<Update[]>;
  /** Opens a window that updates a tool with its maker's own command. */
  openToolUpdate(id: string): Promise<Opened>;
  /** Whether the update window last opened for a tool is still open. */
  updateWindowOpen(id: string): Promise<boolean>;
  /**
   * Finds the program behind a command the customer wants to add, or
   * rejects with why it cannot be added. Runs no session.
   */
  profileCommand(command: string): Promise<string>;
  /** Looks for the tools the app knows by name but has no connector for. */
  knownTools(): Promise<KnownTool[]>;
  /** Opens a window that installs, signs in to or updates a known tool. */
  openKnown(id: string, action: KnownAction): Promise<Opened>;
  /** Whether the window last opened for a known tool is still open. */
  knownWindowOpen(id: string): Promise<boolean>;
  /** Gives a model the entrance test. This runs one session of the tool. */
  entranceTest(tool: ToolId, model: string | null): Promise<TestResult>;
  entranceResults(): Promise<TestResult[]>;
  /**
   * Searches for each maker's strongest model and compares them blind.
   * This runs several sessions and can take many minutes.
   */
  findStrongest(tool: ToolId, model: string | null): Promise<Comparison>;
  /** Has a tested model work out a tool's profile from its help text. */
  profilePropose(command: string, tool: ToolId, model: string | null): Promise<Profile>;
  /** Runs a profile once with a short test message. */
  profileCheck(profile: Profile): Promise<ProbeResult>;
  strongest(): Promise<Comparison | null>;
  /** Opens a window that runs the tool's own sign-in. */
  openSignIn(tool: ToolId): Promise<SignIn>;
  /** Asks a tool about itself. Uses none of the customer's plan. */
  discoverTool(tool: ToolId): Promise<Discovery>;
  discoveries(): Promise<Discovery[]>;
  snapshot(): Promise<Snapshot>;
  chatHistory(): Promise<Chat>;
  chatSend(message: string): Promise<ChatTurn>;
  plan(): Promise<Plan | null>;
  /** Drafts the plan, or redrafts it with the changes asked for. */
  planDraft(changes: string | null): Promise<Plan>;
  planApprove(part: Part): Promise<Plan>;
  planSave(): Promise<Plan>;
  addChangeRequest(text: string, urgency: Urgency): Promise<ChangeRequest>;
  /** Opens a folder picker. Resolves to null when the customer cancels. */
  pickFolder(): Promise<string | null>;
  openExternal(url: string): Promise<void>;
}

export const TOOL_NAMES: Record<ToolId, string> = {
  ClaudeCode: "Claude Code",
  Codex: "Codex",
  Antigravity: "Antigravity",
  OpenCode: "OpenCode",
  Other: "Another tool",
};
