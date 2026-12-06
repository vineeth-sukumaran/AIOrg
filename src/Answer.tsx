import { Fragment } from "react";

import { parseInline, parseMarkdown } from "./markdownParse";
import type { Inline } from "./markdownParse";

function Parts({ parts }: { parts: Inline[] }) {
  return (
    <>
      {parts.map((part, i) => {
        switch (part.kind) {
          case "code":
            return <code key={i}>{part.text}</code>;
          case "bold":
            return (
              <strong key={i}>
                <Parts parts={part.parts} />
              </strong>
            );
          case "italic":
            return (
              <em key={i}>
                <Parts parts={part.parts} />
              </em>
            );
          default:
            return <Fragment key={i}>{part.text}</Fragment>;
        }
      })}
    </>
  );
}

function Lines({ lines }: { lines: Inline[][] }) {
  return (
    <>
      {lines.map((line, i) => (
        <Fragment key={i}>
          {i > 0 && <br />}
          <Parts parts={line} />
        </Fragment>
      ))}
    </>
  );
}

/**
 * Draws one line an AI model wrote, such as a rule or an example in the
 * plan, with its `code` and **bold** shown as such.
 */
export function Line({ text }: { text: string }) {
  return <Parts parts={parseInline(text)} />;
}

/**
 * Draws an AI model's answer. The text is only ever placed as text, so
 * nothing in an answer can run or change the window.
 */
export function Answer({ text }: { text: string }) {
  return (
    <div className="answer">
      {parseMarkdown(text).map((block, i) => {
        switch (block.kind) {
          case "heading":
            return (
              <p key={i} className="answer-heading">
                <Parts parts={block.parts} />
              </p>
            );
          case "code":
            return (
              <pre key={i}>
                <code>{block.text}</code>
              </pre>
            );
          case "table":
            return (
              <div key={i} className="answer-table">
                <table>
                  <thead>
                    <tr>
                      {block.head.map((cell, c) => (
                        <th key={c}>
                          <Parts parts={cell} />
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {block.rows.map((row, r) => (
                      <tr key={r}>
                        {row.map((cell, c) => (
                          <td key={c}>
                            <Parts parts={cell} />
                          </td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            );
          case "list": {
            const items = block.items.map((item, n) => (
              <li key={n} value={item.number ?? undefined}>
                <Lines lines={item.lines} />
              </li>
            ));
            return block.ordered ? <ol key={i}>{items}</ol> : <ul key={i}>{items}</ul>;
          }
          default:
            return (
              <p key={i}>
                <Lines lines={block.lines} />
              </p>
            );
        }
      })}
    </div>
  );
}
