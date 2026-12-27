// Run with Node 26 and an extracted release binary:
// node scripts/native-stream-smoke.mjs /path/to/owlyd
// All credentials, storage and upstream traffic are local to this test.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const binary = process.argv[2] ?? "target/debug/owlyd";
const smoke = fileURLToPath(new URL("./api-smoke.sh", import.meta.url));
const fixture = JSON.parse(await readFile(new URL("../docs/native-stream-v1.json", import.meta.url)));
const { path, transcripts } = fixture;
const { request: prompt, frames: expected } = transcripts.find(
  (turn) => turn.mode === "shared" && turn.frames.at(-1).type === "done",
);
assert.equal(path, "/ws/chat/stream");
assert.equal(fixture.version, 1);

async function check(shared) {
  const dir = await mkdtemp("/tmp/owly-stream-");
  const env = { HOME: dir, PATH: process.env.PATH, OWLY_CI: "1", RUST_LOG: "error" };
  const options = ["--config-dir", dir];
  let token = "owly_" + randomUUID();
  let release;
  const provider = createServer(async (req, res) => {
    assert.equal(req.url, "/v1/chat/completions");
    let body = "";
    for await (const chunk of req) body += chunk;
    const request = JSON.parse(body);
    assert.equal(request.stream, true);
    if (shared) assert.equal(request.tools, undefined);
    res.writeHead(200, { "Content-Type": "text/event-stream" });
    function delta(content) {
      res.write("data: " + JSON.stringify({ choices: [{ delta: { content } }] }) + "\n\n");
    }
    release = () => {
      delta(expected[1].content);
      res.end("data: [DONE]\n\n");
    };
    delta(expected[0].content);
  });
  let daemon;
  let socket;
  try {
    provider.listen(0, "127.0.0.1");
    await once(provider, "listening");
    await writeFile(dir + "/config.toml", [
      'default_provider = "openai"',
      'default_model = "owly_test_model"',
      'default_temperature = 0.0',
      'api_key = "owly_test_credential"',
      'api_url = "http://127.0.0.1:' + provider.address().port + '/v1"',
      '[gateway]',
      'require_pairing = true',
      'paired_tokens = ["' + token + '"]',
      '[browser]',
      'enabled = false',
      '[memory]',
      'backend = "none"',
      'auto_save = false',
    ].join("\n"), { mode: 0o600 });
    daemon = spawn(binary, [
      ...options, ...(shared ? ["daemon", "--shared"] : ["gateway"]),
      "--host", "127.0.0.1", "--port", "0"
    ], { env, stdio: ["ignore", "pipe", "inherit"] });
    const signal = AbortSignal.timeout(20000);
    let base;
    for await (const line of createInterface({ input: daemon.stdout, signal })) {
      base = line.match(/listening on (http:\/\/127\.0\.0\.1:\d+)/i)?.[1];
      if (base) break;
    }
    assert.ok(base, "Gateway did not start");
    execFileSync(smoke, [], { env: { ...env, OWLY_URL: base }, stdio: "inherit" });
    const doc = await (await fetch(base + "/api/openapi.json", { signal })).json();
    assert.equal(doc.paths[path]?.get?.["x-owly-stream-version"], 1);
    if (shared) {
      const invitation = JSON.parse(execFileSync(binary, [...options, "invite"], { env }));
      const login = await fetch(base + "/api/auth/login", {
        method: "POST", signal,
        headers: { "X-Pairing-Code": invitation.code, "Content-Type": "application/json" },
        body: JSON.stringify({ client: "owly_smoke" }),
      });
      assert.equal(login.status, 200);
      token = (await login.json()).token;
    }
    const headers = { Authorization: "Bearer " + token };
    socket = new WebSocket(base.replace("http:", "ws:") + path, { headers });
    const frames = [];
    const closed = once(socket, "close", { signal });
    socket.onmessage = ({ data }) => {
      const frame = JSON.parse(data);
      frames.push(frame);
      if (frames.length === 1 && frame.type === "chunk") release();
    };
    await once(socket, "open", { signal });
    socket.send(JSON.stringify(prompt));
    await closed;
    const id = frames.at(-1)?.thread_id;
    assert.match(id, /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/);
    assert.deepEqual(frames, [...expected.slice(0, -1), { ...expected.at(-1), thread_id: id }]);
    const saved = await (await fetch(base + "/api/session/" + id, { headers, signal })).json();
    assert.deepEqual(saved.messages, [
      { role: "user", content: prompt.content },
      { role: "assistant", content: expected.at(-1).full_response },
    ]);
    console.log(doc.info.version, shared ? "shared" : "local", "received first chunk before upstream completion and verified saved history");
  } finally {
    socket?.close();
    if (daemon && daemon.exitCode === null && daemon.signalCode === null) {
      daemon.kill();
      await once(daemon, "exit");
    }
    provider.close();
    provider.closeAllConnections();
    await rm(dir, { recursive: true, force: true });
  }
}

await check(false);
await check(true);
