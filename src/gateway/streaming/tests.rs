mod fixtures;

use fixtures::{Client, Fixture};
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn shared_stream_authenticates_sends_early_text_and_commits_only_to_the_employee() {
    let mut host = Fixture::new().await;
    let addr = host.shared().await;
    let a = Client::new(addr, host.employee());
    let b = Client::new(addr, host.employee());
    let code = host.owner.issue_code();
    let owner = host.owner.exchange(&code.code).unwrap();
    Client::new(addr, owner.access_token).rejected().await;
    Client::new(addr, "owly_invalid").rejected().await;
    let doc = a.json("/api/openapi.json").await;
    assert_eq!(
        doc["paths"]["/ws/chat/stream"]["get"]["x-owly-stream-version"],
        1
    );
    assert!(doc["paths"].get("/ws/chat").is_none());
    assert!(
        !doc["components"]["schemas"]["ChatStreamFrame"]
            .to_string()
            .contains("tool_call")
    );

    let mut chat = a.turn("Hello", None).await;
    let upstream = host.next().await;
    assert!(upstream.request["tools"].is_null());
    assert_eq!(
        upstream.request["messages"],
        json!([{"role":"user","content":"Hello"}])
    );
    let event = "data: {\"choices\":[{\"delta\":{\"content\":\"Hi 🦉\"}}]}\r\n\r\n";
    let split = event.find('🦉').unwrap() + 1;
    upstream.send(&event.as_bytes()[..split]).await;
    upstream.send(&event.as_bytes()[split..]).await;
    assert_eq!(chat.frame("chunk").await["content"], "Hi 🦉");
    assert_eq!(a.json("/api/history").await["history"], json!([]));
    upstream.text("!").await;
    upstream.done().await;
    assert_eq!(chat.frame("chunk").await["content"], "!");
    let done = chat.frame("done").await;
    assert_eq!(done["full_response"], "Hi 🦉!");
    let id = done["thread_id"].as_str().unwrap();
    assert!(Uuid::parse_str(id).is_ok());
    let path = format!("/api/session/{id}");
    assert_eq!(
        a.json(&path).await["messages"],
        json!([
            {"role":"user","content":"Hello"}, {"role":"assistant","content":"Hi 🦉!"}
        ])
    );
    assert_eq!(b.get(&path).await.status(), 404);
    assert_eq!(b.json("/api/history").await["history"], json!([]));
    let denied = b
        .turn("other employee", Some(id))
        .await
        .frame("error")
        .await;
    assert_eq!(denied["message"], "Session not found");
    let mut next = a.turn("follow-up", Some(id)).await;
    let upstream = host.next().await;
    assert_eq!(upstream.request["messages"][1]["content"], "Hi 🦉!");
    upstream.text("continued").await;
    upstream.done().await;
    next.frame("chunk").await;
    assert_eq!(next.frame("done").await["thread_id"], id);
    assert_eq!(a.json(&path).await["messages"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn shared_cancellation_releases_http_lane_preserves_history_and_shares_quota() {
    let mut host = Fixture::new().await;
    host.config.gateway.webhook_rate_limit_per_minute = 2;
    let addr = host.shared().await;
    let a = Client::new(addr, host.employee());
    let seed: serde_json::Value = a
        .post(json!({"message":"first"}))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(seed["response"], "legacy");
    let id = seed["thread_id"].as_str().unwrap();
    let mut chat = a.turn("cancel", Some(id)).await;
    let upstream = host.next().await;
    upstream.text("unsaved").await;
    chat.frame("chunk").await;
    assert_eq!(
        a.post(json!({"message":"busy","thread_id":id}))
            .await
            .status(),
        409
    );
    chat.ws.close(None).await.unwrap();
    upstream.cancelled().await;
    assert_eq!(
        a.post(json!({"message":"quota","thread_id":id}))
            .await
            .status(),
        429
    );
    assert_eq!(
        a.json(&format!("/api/session/{id}")).await["messages"],
        json!([
            {"role":"user","content":"first"}, {"role":"assistant","content":"legacy"}
        ])
    );
    let b = Client::new(addr, host.employee());
    assert_eq!(b.post(json!({"message":"other"})).await.status(), 200);
}

#[tokio::test]
async fn failed_truncated_or_revoked_turns_emit_one_safe_error_and_no_history() {
    let mut host = Fixture::new().await;
    let addr = host.shared().await;
    let a = Client::new(addr, host.employee());
    let mut malformed = a.socket("/ws/chat/stream").await.unwrap();
    malformed
        .send(json!({"type":"message","content":" ","employee_id":"owly_private"}))
        .await;
    assert_eq!(
        malformed.frame("error").await["message"],
        "Invalid chat request"
    );

    for mode in ["failed", "truncated", "extra", "revoked"] {
        let mut chat = a.turn(mode, None).await;
        let upstream = host.next().await;
        upstream.text("partial").await;
        chat.frame("chunk").await;
        match mode {
            "failed" => {
                upstream
                    .event(json!({"error":{"message":"owly_private"}}))
                    .await
            }
            "truncated" => drop(upstream),
            "extra" => {
                chat.send(json!({"type":"message","content":"second"}))
                    .await
            }
            _ => {
                assert!(host.sessions.logout(&a.token).unwrap());
                upstream.text("owly_private").await;
            }
        }
        let error = chat.frame("error").await;
        assert!(!error.to_string().contains("owly_private"));
        if mode != "revoked" {
            assert_eq!(a.json("/api/history").await["history"], json!([]));
        }
    }
}

#[tokio::test]
async fn local_tools_are_correlated_scoped_and_redacted_while_legacy_chat_still_works() {
    let mut host = Fixture::new().await;
    std::fs::write(
        host.config.workspace_dir.join("private.txt"),
        "owly_private_output",
    )
    .unwrap();
    let (addr, _shutdown) = host.local().await;
    let local = Client::new(addr, "owly_local");
    Client::new(addr, "owly_invalid").rejected().await;
    let doc = local.json("/api/openapi.json").await;
    assert_eq!(
        doc["paths"]["/ws/chat/stream"]["get"]["x-owly-stream-version"],
        1
    );
    assert!(
        doc["paths"]["/ws/chat"]["get"]
            .get("x-owly-stream-version")
            .is_none()
    );
    let mut legacy = local.socket("/ws/chat").await.unwrap();
    legacy
        .send(json!({"type":"message","content":"legacy"}))
        .await;
    assert_eq!(
        legacy.read().await,
        json!({"type":"done","full_response":"legacy"})
    );
    let mut tool_turn = local.turn("read the file", None).await;
    let first = host.next().await;
    assert!(
        first.request["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["function"]["name"] == "file_read")
    );
    let mut other = local.turn("another turn", None).await;
    let other_upstream = host.next().await;
    first.event(json!({"choices":[{"delta":{
        "reasoning_content":"owly_private_reasoning",
        "tool_calls":[{"index":0,"id":"owly_private_provider_id","function":{"name":"file_","arguments":"{\"path\":"}}]
    }}]})).await;
    first
        .event(json!({"choices":[{"delta":{
        "tool_calls":[{"index":0,"function":{"name":"read","arguments":"\"private.txt\"}"}}]
    }, "finish_reason":"tool_calls"}]}))
        .await;
    first.done().await;
    let call = tool_turn.frame("tool_call").await;
    let id = call["id"].as_str().unwrap();
    assert!(Uuid::parse_str(id).is_ok());
    assert_eq!(
        call,
        json!({"v":1,"seq":0,"type":"tool_call","id":id,"name":"file_read"})
    );
    let result = tool_turn.frame("tool_result").await;
    assert_eq!(
        result,
        json!({"v":1,"seq":1,"type":"tool_result","id":id,"name":"file_read","output":"Completed"})
    );
    let final_step = host.next().await;
    assert!(
        final_step.request["messages"]
            .to_string()
            .contains("owly_private_output")
    );
    other_upstream.text("independent").await;
    other_upstream.done().await;
    assert_eq!(other.frame("chunk").await["content"], "independent");
    assert_eq!(other.frame("done").await["full_response"], "independent");
    final_step.text("<pla").await;
    final_step.text("n>owly_private_plan</plan>Visible").await;
    assert_eq!(tool_turn.frame("chunk").await["content"], "Visible");
    final_step.done().await;
    let done = tool_turn.frame("done").await;
    assert_eq!(done["full_response"], "Visible");
    let path = format!("/api/session/{}", done["thread_id"].as_str().unwrap());
    assert_eq!(
        local.json(&path).await["messages"],
        json!([
            {"role":"user","content":"read the file"}, {"role":"assistant","content":"Visible"}
        ])
    );
}

#[tokio::test]
async fn local_cancellation_drops_provider_without_creating_running_history() {
    let mut host = Fixture::new().await;
    let (addr, _shutdown) = host.local().await;
    let local = Client::new(addr, "owly_local");
    let id = Uuid::new_v4().to_string();
    let mut turn = local.turn("cancel me", Some(&id)).await;
    let upstream = host.next().await;
    upstream.text("partial").await;
    turn.frame("chunk").await;
    turn.ws.close(None).await.unwrap();
    upstream.cancelled().await;
    assert_eq!(local.get(&format!("/api/session/{id}")).await.status(), 404);
    assert_eq!(local.json("/api/history").await["history"], json!([]));
}

#[tokio::test]
async fn unsupported_provider_never_falls_through_to_codex_or_fakes_deltas() {
    let mut host = Fixture::new().await;
    host.config.default_provider = Some("anthropic".into());
    let addr = host.shared().await;
    let chat = Client::new(addr, host.employee());
    let error = chat.turn("unsupported", None).await.frame("error").await;
    assert_eq!(error["message"], super::UNSUPPORTED);
    assert_eq!(chat.json("/api/history").await["history"], json!([]));
}

#[tokio::test]
async fn codex_forwards_only_output_deltas_and_runs_prompt_guided_tools_locally() {
    let mut host = Fixture::new().await;
    host.config.default_provider = Some("openai-codex".into());
    let _url = crate::environment::test::scoped_set_var(
        "OWLY_CODEX_RESPONSES_URL",
        host.config.api_url.as_ref().unwrap(),
    );
    let (addr, _shutdown) = host.local().await;
    let local = Client::new(addr, "owly_local");
    let mut turn = local.turn("check memory", None).await;
    let first = host.next().await;
    assert!(
        first.request["instructions"]
            .as_str()
            .unwrap()
            .contains("<tool_call>")
    );
    first
        .event(json!({"type":"response.reasoning_summary_text.delta","delta":"owly_private"}))
        .await;
    for delta in [
        "checking",
        "<tool_ca",
        r#"ll>{"name":"memory_recall","arguments":{"query":"owly_private"}}</tool_call>"#,
    ] {
        first
            .event(json!({"type":"response.output_text.delta","delta":delta}))
            .await;
    }
    assert_eq!(turn.frame("chunk").await["content"], "checking");
    first.event(json!({"type":"response.completed"})).await;
    let call = turn.frame("tool_call").await;
    assert_eq!(call["name"], "memory_recall");
    let result = turn.frame("tool_result").await;
    assert_eq!(result["id"], call["id"]);
    assert_eq!(result["output"], "Completed");
    let second = host.next().await;
    second
        .event(json!({"type":"response.output_text.delta","delta":"complete"}))
        .await;
    assert_eq!(turn.frame("chunk").await["content"], "complete");
    second
        .event(json!({"type":"response.output_text.done","text":"complete"}))
        .await;
    second.event(json!({"type":"response.completed"})).await;
    let done = turn.frame("done").await;
    assert_eq!(done["full_response"], "complete");
    let saved = local
        .json(&format!(
            "/api/session/{}",
            done["thread_id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(
        saved["messages"],
        json!([
            {"role":"user","content":"check memory"},{"role":"assistant","content":"complete"}
        ])
    );
}

#[tokio::test]
async fn local_write_failure_after_the_last_delta_never_reports_success() {
    let mut host = Fixture::new().await;
    let (addr, _shutdown) = host.local().await;
    let local = Client::new(addr, "owly_local");
    let mut turn = local.turn("write failure", None).await;
    let upstream = host.next().await;
    upstream.text("partial").await;
    turn.frame("chunk").await;
    let db = rusqlite::Connection::open(host.config.workspace_dir.join("state/tasks.db")).unwrap();
    db.execute_batch("CREATE TRIGGER reject_turn BEFORE INSERT ON task_records BEGIN SELECT RAISE(ABORT, 'owly_private'); END;").unwrap();
    upstream.done().await;
    let error = turn.frame("error").await;
    assert!(!error.to_string().contains("owly_private"));
    assert_eq!(local.json("/api/history").await["history"], json!([]));
}
