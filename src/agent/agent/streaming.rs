//! An interactive turn has a stricter persistence boundary than a recoverable
//! CLI task. No running tasks, failed attempts, or tool checkpoints are visible
//! in conversation history if the client disconnects.

use super::*;
use crate::providers::streaming::TurnEvent;
use uuid::Uuid;

impl Agent {
    pub(crate) async fn stream_turn(
        mut self,
        thread_id: &str,
        message: &str,
        stream: &dyn TurnStream,
    ) -> Result<String> {
        // Hold the store outside the loop. Dropping this future simply discards
        // the in-memory attempt, without a compensating write or a rollback race.
        let store = self
            .task_store
            .take()
            .ok_or_else(|| anyhow::anyhow!("Task store unavailable"))?;
        let (mut turns, note) = task_store::load_resumable_state(store.as_ref(), thread_id)
            .await?
            .unwrap_or_default();
        self.history = task_store::resumable_turns_to_conversation_messages(turns.clone());
        self.latest_checkpoint_note = note;
        let auto_save = std::mem::take(&mut self.auto_save);
        let response = self.turn_inner(message, Some(stream)).await?;
        anyhow::ensure!(!response.trim().is_empty(), "No displayable response");
        // Store only complete public pairs. In particular XML tool results are
        // internal user-role messages and must not appear as employee input.
        turns.push(ChatMessage::user(message));
        turns.push(ChatMessage::assistant(&response));
        let keep = self.config.max_history_messages.max(2) / 2 * 2;
        turns.drain(..turns.len().saturating_sub(keep));
        store
            .save_snapshot(TaskSnapshot {
                task_id: thread_id.into(),
                thread_id: thread_id.into(),
                channel: "gateway".into(),
                provider: self.provider_name,
                model: self.model_name,
                status: TaskStatus::Completed,
                execution_history: turns.clone(),
                resumable_history: turns,
                latest_checkpoint_note: None,
                final_response: Some(response.clone()),
                last_error: None,
            })
            .await?;
        if auto_save {
            let _ = self
                .memory
                .store("user_msg", message, MemoryCategory::Conversation, None)
                .await;
        }
        Ok(response)
    }

    pub(super) async fn execute_tracked_tool(
        &self,
        call: &ParsedToolCall,
        stream: Option<&dyn TurnStream>,
    ) -> Result<ToolExecutionResult> {
        // Never echo an arbitrary name or ID supplied by a model. The regular
        // executor below owns tool lookup, permissions and execution.
        let Some((stream, tool)) = stream.zip(self.tools.iter().find(|t| t.name() == call.name))
        else {
            return Ok(self.execute_tool_call(call).await);
        };
        let id = Uuid::new_v4();
        let name = tool.name();
        stream.emit(TurnEvent::ToolCall { id, name }).await?;
        let result = self.execute_tool_call(call).await;
        stream
            .emit(TurnEvent::ToolResult {
                id,
                name,
                success: result.success,
            })
            .await?;
        Ok(result)
    }
}
