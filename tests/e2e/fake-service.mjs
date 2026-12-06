// A stand-in for a model service that speaks the OpenAI chat format, for
// tests. It answers every request with READY and reports made-up token
// counts. Run: node tests/e2e/fake-service.mjs <port> <key> <log file>
import http from "node:http";
import { appendFileSync } from "node:fs";
const port = Number(process.argv[2] ?? 4010), key = process.argv[3] ?? "test-key", log = process.argv[4] ?? "fake-service.log";
http.createServer((req, res) => {
  let body = "";
  req.on("data", (c) => (body += c));
  req.on("end", () => {
    const auth = req.headers.authorization ?? "";
    let wanted = "";
    try { const j = JSON.parse(body || "{}"); wanted = JSON.stringify({ model: j.model, stream: j.stream, messages: (j.messages ?? []).length, last: String((j.messages ?? []).at(-1)?.content ?? "").slice(0, 80) }); } catch {}
    appendFileSync(log, `${req.method} ${req.url} key_ok=${auth === "Bearer " + key} ${wanted}\n`);
    if (auth !== "Bearer " + key) { res.writeHead(401, { "content-type": "application/json" }); return res.end(JSON.stringify({ error: { message: "wrong key" } })); }
    if (!req.url.endsWith("/chat/completions")) { res.writeHead(404); return res.end("{}"); }
    const text = body.includes("title") && body.includes("Generate") ? "Test" : "READY";
    res.writeHead(200, { "content-type": "text/event-stream" });
    const chunk = (delta, extra = {}) => res.write(`data: ${JSON.stringify({ id: "c1", object: "chat.completion.chunk", created: 1, model: "test", choices: [{ index: 0, delta, finish_reason: null }], ...extra })}\n\n`);
    chunk({ role: "assistant", content: "" });
    chunk({ content: text });
    res.write(`data: ${JSON.stringify({ id: "c1", object: "chat.completion.chunk", created: 1, model: "test", choices: [{ index: 0, delta: {}, finish_reason: "stop" }], usage: { prompt_tokens: 1234, completion_tokens: 5, total_tokens: 1239 } })}\n\n`);
    res.write("data: [DONE]\n\n");
    res.end();
  });
}).listen(port, "127.0.0.1");
