import type { CSSProperties } from "react";

import type { ProcessView, Scope } from "../api";
import { plural } from "../format";

const PER_SCOPE: Record<Scope, string> = {
  Product: "",
  Feature: ", per feature",
  SoftwareSystem: ", per software system",
  Component: ", per component",
};

function plateState(p: ProcessView): string {
  if (p.failed > 0) return "failed";
  if (p.in_progress > 0) return "busy";
  if (p.active_seats > 0) return "staffed";
  if (p.done > 0) return "done";
  return "";
}

function workText(p: ProcessView): string {
  const parts = [];
  if (p.queued > 0) parts.push(`${p.queued} queued`);
  if (p.in_progress > 0) parts.push(`${p.in_progress} in progress`);
  if (p.done > 0) parts.push(`${p.done} done`);
  if (p.failed > 0) parts.push(`${p.failed} failed`);
  return parts.join(", ");
}

function Plate({ process, right }: { process: ProcessView; right?: boolean }) {
  const work = workText(process);
  return (
    <div className={`plate ${right ? "right" : ""} ${plateState(process)}`}>
      <div className="pid">{process.id}</div>
      <div className="ptitle">{process.title}</div>
      <div className="pmeta">
        {process.role_title}
        {PER_SCOPE[process.scope]}
      </div>
      <div className="pmeta">
        {process.active_seats > 0 ? (
          <strong>{plural(process.active_seats, "seat")} active</strong>
        ) : (
          "No seat yet"
        )}
        {work && <strong>{`. ${work}`}</strong>}
      </div>
    </div>
  );
}

/**
 * The V: what is defined on the left is verified by the process opposite
 * it on the right. Each level sits further in than the one above.
 */
export function VModel({ processes }: { processes: ProcessView[] }) {
  const left = processes.filter((p) => p.side === "Left");
  const byId = new Map(processes.map((p) => [p.id, p]));

  return (
    <div className="vee">
      <div className="vee-heads">
        <span>Define and build</span>
        <span>Verify</span>
      </div>
      {left.map((process, level) => {
        const opposite = process.verified_by
          ? byId.get(process.verified_by)
          : undefined;
        return (
          <div
            className="vee-row"
            key={process.id}
            style={{ "--level": level } as CSSProperties}
          >
            <Plate process={process} />
            <div className="vee-link" aria-hidden="true" />
            {opposite ? (
              <Plate process={opposite} right />
            ) : (
              <div className="plate right customer">
                <div className="pid">Acceptance</div>
                <div className="ptitle">You accept each increment</div>
                <div className="pmeta">Customer</div>
                <div className="pmeta">Against the examples you approved</div>
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
