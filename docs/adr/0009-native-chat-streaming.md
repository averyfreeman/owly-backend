# ADR-0009 — Native chat streaming

## Decision

A client can opt in when the GET operation at `/ws/chat/stream` advertises `x-owly-stream-version` equal to 1. The legacy WebSocket and HTTP chat endpoints keep their existing behavior.

Each connection carries one authenticated message. The gateway forwards provider text as it arrives, numbers frames from zero, and sends one terminal `done` or `error` frame. The saved `full_response` supersedes incremental text, which may include progress from earlier model steps. Closing the socket drops the running future. There is no replay. Clients should never automatically resubmit a turn after sending it.

Local requests use the same agent, tool policies, conversation lanes and pinned skills as HTTP chat. Only registered tool names, fresh correlation IDs and success or failure labels reach the client. Shared requests remain text-only and use the employee's own storage, quota and conversation lane. The stream never subscribes to global observability events.

## Consequences

OpenAI Chat Completions and Codex Responses expose incremental text. Other providers return an explicit error. A stream uses its selected primary provider without automatic retries to avoid repeated output or tool side effects.

Only a completed user and assistant pair is committed. A disconnect before completion leaves the previous conversation intact. Disconnecting after the commit can prevent delivery of the final frame. Cancellation cannot undo tool side effects that have already occurred.

## Verification

The release includes [example WebSocket transcripts](../native-stream-v1.json) and the [OpenAPI contract](../openapi.json). From the matching source checkout, run `node scripts/native-stream-smoke.mjs /path/to/owlyd` with Node 26 and the extracted binary. The script starts both gateway modes on loopback and verifies that the client can read the first delta while the provider is still waiting to send the rest of its reply.
