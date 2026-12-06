import type { Limit, ToolId, Usage } from "./api";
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

/** "router::maker/big" becomes "maker/big (service router)". */
export function modelText(model: string): string {
  const at = model.indexOf("::");
  return at > 0 ? `${model.slice(at + 2)} (service ${model.slice(0, at)})` : model;
}

export function toolAndModel(tool: ToolId | null, model: string | null): string {
  if (!tool) return "Not chosen";
  if (tool === "Other") {
    // The model names the tool that was added, and perhaps a model of it.
    const at = (model ?? "").indexOf("::");
    return at > 0
      ? `${(model ?? "").slice(0, at)}, ${(model ?? "").slice(at + 2)}`
      : `${model ?? "A tool you added"}, default model`;
  }
  return model
    ? `${TOOL_NAMES[tool]}, ${modelText(model)}`
    : `${TOOL_NAMES[tool]}, default model`;
}

/** "https://github.com/owner/name.git" becomes "owner/name". */
export function repoName(url: string | null): string {
  if (!url) return "Not set";
  const m = url.trim().match(/github\.com[/:]([\w.-]+)\/([\w.-]+?)(?:\.git)?\/?$/);
  return m ? `${m[1]}/${m[2]}` : url;
}

/** "Weekly: 92% left, starts again 12 Dec 2026, 23:59". */
export function limitText(limit: Limit): string {
  const left =
    limit.remaining_percent === null
      ? "amount left not reported"
      : `${Math.round(limit.remaining_percent)}% left`;
  // While nothing is used, tools report a reset time that only moves along
  // with the clock, so it says nothing.
  const used = limit.remaining_percent === null || limit.remaining_percent < 100;
  const again = limit.resets_at && used ? `, starts again ${when(limit.resets_at)}` : "";
  return `${limit.name}: ${left}${again}`;
}

/** 75000 becomes "75,000". */
export function count(n: number): string {
  return Math.round(n).toLocaleString();
}
