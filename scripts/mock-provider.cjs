// Minimal OpenAI-compatible mock server for harness smoke testing.
// Responds to /v1/chat/completions: first call returns a tool call
// (get_workspace_orientation), subsequent calls return a final answer.
const http = require("http");

let callCount = 0;
const server = http.createServer((req, res) => {
  if (req.method === "POST" && req.url.includes("/chat/completions")) {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      callCount += 1;
      res.writeHead(200, { "Content-Type": "application/json" });
      if (callCount === 1) {
        res.end(
          JSON.stringify({
            id: "mock-1",
            object: "chat.completion",
            choices: [
              {
                index: 0,
                message: {
                  role: "assistant",
                  content: null,
                  tool_calls: [
                    {
                      id: "call_1",
                      type: "function",
                      function: {
                        name: "get_workspace_orientation",
                        arguments: JSON.stringify({ workspace_id: "brainiak-test" }),
                      },
                    },
                  ],
                },
                finish_reason: "tool_calls",
              },
            ],
            usage: { prompt_tokens: 100, completion_tokens: 20, total_tokens: 120 },
          }),
        );
      } else {
        res.end(
          JSON.stringify({
            id: "mock-2",
            object: "chat.completion",
            choices: [
              {
                index: 0,
                message: {
                  role: "assistant",
                  content:
                    "Smoke test completed: the harness called get_workspace_orientation via the McpToolProvider and returned this final answer.",
                },
                finish_reason: "stop",
              },
            ],
            usage: { prompt_tokens: 200, completion_tokens: 40, total_tokens: 240 },
          }),
        );
      }
    });
  } else if (req.url.includes("/models")) {
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end(JSON.stringify({ object: "list", data: [{ id: "mock-model" }] }));
  } else {
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end('{"status":"ok"}');
  }
});

server.listen(11434, () =>
  console.log("mock provider listening on http://127.0.0.1:11434"),
);
