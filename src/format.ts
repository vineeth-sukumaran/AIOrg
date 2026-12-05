import type { ToolId, Usage } from "./api";
import { TOOL_NAMES } from "./api";

/** 5200 becomes "5.2k", 1300000 becomes "1.3M". */
export function compact(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 10_000) return `${Math.round(n / 1000)}k`;
  if (n >= 1000) return `${(n / 1000).toFixed(1)}k`;
  return String(n);
}

export function usageText(u: Usage): string {
  return `${compact(u.input_tokens)} tokens in, ${compact(u.output_tokens)} out`;
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

export function when(epochSeconds: number): string {
  return new Date(epochSeconds * 1000).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

export function toolAndModel(tool: ToolId | null, model: string | null): string {
  if (!tool) return "Not chosen";
  return model ? `${TOOL_NAMES[tool]}, ${model}` : `${TOOL_NAMES[tool]}, default model`;
}

/** "https://github.com/owner/name.git" becomes "owner/name". */
export function repoName(url: string | null): string {
  if (!url) return "Not set";
  const m = url.trim().match(/github\.com[/:]([\w.-]+)\/([\w.-]+?)(?:\.git)?\/?$/);
  return m ? `${m[1]}/${m[2]}` : url;
}
