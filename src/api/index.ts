import { invoke } from "@tauri-apps/api/core";
import type { Api } from "./types";

export * from "./types";

/** True when the page runs inside the desktop app, false in a plain browser. */
export const inApp =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const desktop: Api = {
  appInfo: () => invoke("app_info"),
  detectTools: () => invoke("detect_tools"),
  loadSetup: () => invoke("load_setup"),
  saveSetup: (state) => invoke("save_setup", { state }),
  finishSetup: () => invoke("finish_setup"),
  gitInfo: () => invoke("git_info"),
  newRepositoryLink: (product) => invoke("new_repository_link", { product }),
  checkRepository: (url) => invoke("check_repository", { url }),
  probeTool: (tool, model) => invoke("probe_tool", { tool, model }),
  keyState: (variable) => invoke("key_state", { variable }),
  openKeyEntry: (variable, service) => invoke("open_key_entry", { variable, service }),
  openInstall: (tool) => invoke("open_install", { tool }),
  openUpdate: (tool) => invoke("open_update", { tool }),
  updates: () => invoke("updates"),
  openToolUpdate: (id) => invoke("open_tool_update", { id }),
  updateWindowOpen: (id) => invoke("update_window_open", { id }),
  profileCommand: (command) => invoke("profile_command", { command }),
  knownTools: () => invoke("known_tools"),
  openKnown: (id, action) => invoke("open_known", { id, action }),
  knownWindowOpen: (id) => invoke("known_window_open", { id }),
  entranceTest: (tool, model) => invoke("entrance_test", { tool, model }),
  entranceResults: () => invoke("entrance_results"),
  findStrongest: (tool, model) => invoke("find_strongest", { tool, model }),
  strongest: () => invoke("strongest"),
  profilePropose: (command, tool, model) => invoke("profile_propose", { command, tool, model }),
  profileCheck: (profile) => invoke("profile_check", { profile }),
  openSignIn: (tool) => invoke("open_sign_in", { tool }),
  discoverTool: (tool) => invoke("discover_tool", { tool }),
  discoveries: () => invoke("discoveries"),
  snapshot: () => invoke("snapshot"),
  chatHistory: () => invoke("chat_history"),
  chatSend: (message) => invoke("chat_send", { message }),
  plan: () => invoke("plan"),
  planDraft: (changes) => invoke("plan_draft", { changes }),
  planApprove: (part) => invoke("plan_approve", { part }),
  planSave: () => invoke("plan_save"),
  addChangeRequest: (text, urgency) =>
    invoke("add_change_request", { text, urgency }),
  pickFolder: async () => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ directory: true, multiple: false });
    return typeof picked === "string" ? picked : null;
  },
  openExternal: async (url) => {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  },
};

let cached: Promise<Api> | null = null;

/**
 * The engine. Inside the desktop app this talks to the real engine. In a
 * plain browser (`npm run dev`) it loads sample data, so screens can be
 * worked on without building the app.
 */
export function api(): Promise<Api> {
  cached ??= inApp
    ? Promise.resolve(desktop)
    : import("./preview").then((m) => m.preview);
  return cached;
}

/** Turns anything thrown by a command into a sentence for the screen. */
export function errorText(e: unknown): string {
  // A refusal by a rule of the app is already a sentence for the customer.
  const plain = (s: string) => s.replace(/^not allowed: /, "");
  if (typeof e === "string") return plain(e);
  if (e instanceof Error) return plain(e.message);
  return "Something went wrong. Try again.";
}
