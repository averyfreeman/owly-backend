use serde_json::{Value, json};

pub(super) fn extend_document(doc: &mut Value) {
    doc["paths"]["/ws/chat/stream"]["get"] = json!({
        "operationId": "connectNativeChatStream",
        "summary": "Stream one authenticated chat turn over WebSocket",
        "description": "Send one message. The server sends ordered frames starting at seq 0 and ends with done or error. The authoritative full_response is saved before done. Closing the socket cancels work. No replay or resumption. Providers without native streaming return an error.",
        "x-owly-stream-version": 1,
        "x-owly-stream-request": {"$ref": "#/components/schemas/ChatStreamRequest"},
        "x-owly-stream-response": {"$ref": "#/components/schemas/ChatStreamFrame"},
        "responses": {
            "101": {"description":"Switching Protocols to WebSocket"},
            "401": {"$ref":"#/components/responses/Unauthorized"},
            "429": {"description":"Chat quota exceeded"}
        }
    });

    let schemas = &mut doc["components"]["schemas"];
    schemas["ChatStreamRequest"] = json!({
        "type":"object", "required":["type","content"], "additionalProperties":false,
        "properties":{
            "type":{"type":"string","const":"message"},
            "content":{"type":"string","minLength":1,"description":"1 to 32768 bytes after trimming whitespace"},
            "thread_id":{"type":["string","null"],"format":"uuid","description":"Existing conversation UUID. Shared gateways require employee ownership."}
        }
    });
    let mut frames = Vec::new();
    for (kind, fields) in [
        ("chunk", vec!["content"]),
        ("tool_call", vec!["id", "name"]),
        ("tool_result", vec!["id", "name", "output"]),
        ("done", vec!["full_response", "thread_id"]),
        ("error", vec!["message"]),
    ] {
        let mut frame = json!({
            "type":"object", "required":["v","seq","type"], "additionalProperties":false,
            "properties":{
                "v":{"type":"integer","const":1},
                "seq":{"type":"integer","minimum":0},
                "type":{"type":"string","const":kind}
            }
        });
        for field in fields {
            frame["required"].as_array_mut().unwrap().push(json!(field));
            frame["properties"][field] = match field {
                "id" => {
                    json!({"type":"string","format":"uuid","description":"Turn-local tool correlation ID"})
                }
                "output" => json!({"type":"string","enum":["Completed","Failed"]}),
                "thread_id" => json!({"type":"string","format":"uuid"}),
                _ => json!({"type":"string"}),
            };
        }
        frames.push(frame);
    }
    schemas["ChatStreamFrame"] = json!({"oneOf":frames});
}
