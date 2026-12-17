//! AHEAD Native Editor Protocol & DTOs
//!
//! Grounded in `docs/development/ahead-editor-contracts.ts` and `docs/development/ahead-editor-mvp.md`.
//! Serves as the typed RPC and storage bridge between the Floem UI, Proxy Session Host,
//! and governing agent runtimes.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Prefix for a user-selected terminal transcript attached to an agent turn.
/// This is a context label, not a filesystem path.
pub const TERMINAL_CONTEXT_PATH_PREFIX: &str = "ahead-terminal://";

pub type Id = String;
pub type Sha256 = String;
pub type GitOid = String;
pub type Timestamp = String;
pub type Revision = u64;
pub type RepoPath = String;

/// JSON-RPC error returned by an ACP agent when the user must authenticate.
pub const ACP_AUTH_REQUIRED_ERROR_CODE: i64 = -32000;

/// JSON-RPC error returned by an ACP agent when a saved session does not exist.
pub const ACP_RESOURCE_NOT_FOUND_ERROR_CODE: i64 = -32002;

/// The six descriptive work categories inferred from the human request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkKind {
    ProductChange,
    CorrectiveDebugging,
    InternalImprovement,
    Investigation,
    Decision,
    OperationalStabilization,
}

impl WorkKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::ProductChange => "Product Change",
            Self::CorrectiveDebugging => "Corrective Debugging",
            Self::InternalImprovement => "Internal Improvement",
            Self::Investigation => "Investigation",
            Self::Decision => "Decision",
            Self::OperationalStabilization => "Operational Stabilization",
        }
    }

    /// Suggests descriptive metadata from the human's starting request.
    /// The host may still accept an explicit classification when one exists.
    pub fn infer_from_request(request: &str) -> Self {
        let request = request.to_ascii_lowercase();
        let has = |terms: &[&str]| terms.iter().any(|term| request.contains(term));

        if has(&[
            "outage",
            "incident",
            "production down",
            "restore service",
            "rollback",
            "recovery",
        ]) {
            Self::OperationalStabilization
        } else if has(&[
            "bug",
            "broken",
            "crash",
            "error",
            "failure",
            "regression",
            "fix ",
        ]) {
            Self::CorrectiveDebugging
        } else if has(&[
            "decide",
            "decision",
            "tradeoff",
            "choose",
            "should we",
            "which approach",
        ]) {
            Self::Decision
        } else if has(&[
            "investigate",
            "explore",
            "research",
            "understand",
            "trace",
            "audit",
            "why ",
        ]) {
            Self::Investigation
        } else if has(&[
            "improve",
            "refactor",
            "cleanup",
            "clean up",
            "optimize",
            "performance",
            "maintain",
        ]) {
            Self::InternalImprovement
        } else if has(&["learn how", "explain how"])
            && TaskIntent::infer_from_request(&request) == TaskIntent::Teaching
        {
            Self::Investigation
        } else {
            Self::ProductChange
        }
    }
}

/// Assistance modes defining the capability ceiling
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssistanceMode {
    /// Read-only tools, no command execution, no automated edit generation or predictions.
    Learn,
    /// Bounded mechanical work, tests for existing behavior, docs, boilerplate scaffolding.
    Assist,
}

impl AssistanceMode {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Learn => "Read-only guidance",
            Self::Assist => "Bounded workspace assistance",
        }
    }
}

/// Task-local intent. Sessions are durable containers, not Learn/Assist modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskIntent {
    Teaching,
    Assistance,
}

impl TaskIntent {
    pub fn assistance_mode(self) -> AssistanceMode {
        match self {
            Self::Teaching => AssistanceMode::Learn,
            Self::Assistance => AssistanceMode::Assist,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Teaching => "Teaching",
            Self::Assistance => "Assistance",
        }
    }

    /// Explicit teaching language creates a teaching task. Requests that
    /// combine teaching with active implementation stay assistance tasks.
    pub fn infer_from_request(request: &str) -> Self {
        let request = request.to_ascii_lowercase();
        let explicit_teaching = [
            "teach me",
            "help me learn",
            "i want to learn",
            "learn about",
            "learn how",
            "help me understand",
            "walk me through",
            "explain why",
            "explain how",
        ]
        .iter()
        .any(|phrase| request.contains(phrase));
        let active_work = [
            "while we",
            "as we",
            "while debugging",
            "while fixing",
            "while implementing",
            "debug this",
            "fix this",
            "implement this",
            "add this",
            "change this",
        ]
        .iter()
        .any(|phrase| request.contains(phrase));

        if explicit_teaching && !active_work {
            Self::Teaching
        } else {
            Self::Assistance
        }
    }
}

/// Native capability flags enforced by the session host
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    ReadContext,
    PresentCode,
    RecordDraft,
    ProposeEdit,
    RunApprovedCheck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionRole {
    Owner,
    Editor,
    Reviewer,
    Viewer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Participant {
    Human {
        id: Id,
        subject: String,
        display_name: String,
    },
    Ai {
        id: Id,
        backend_id: Id,
        on_behalf_of: Id,
        display_name: String,
    },
    System {
        id: Id,
        service: String,
        display_name: String,
    },
}

impl Participant {
    pub fn id(&self) -> &str {
        match self {
            Self::Human { id, .. }
            | Self::Ai { id, .. }
            | Self::System { id, .. } => id,
        }
    }

    pub fn display_name(&self) -> &str {
        match self {
            Self::Human { display_name, .. }
            | Self::Ai { display_name, .. }
            | Self::System { display_name, .. } => display_name,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPolicySnapshot {
    pub id: Id,
    pub sha256: Sha256,
    pub assistance: String,
    pub work_item_required_before_phase: Option<String>,
    pub allowed_provider_ids: Vec<Id>,
    pub private_session: bool,
    pub external_writes: String,
    pub predictions: String,
}

impl Default for SessionPolicySnapshot {
    fn default() -> Self {
        Self {
            id: "policy-default".to_string(),
            sha256:
                "0000000000000000000000000000000000000000000000000000000000000000"
                    .to_string(),
            assistance: "maieutic-strict".to_string(),
            work_item_required_before_phase: Some("implement".to_string()),
            allowed_provider_ids: vec!["local-builtin".to_string()],
            private_session: true,
            external_writes: "human-only".to_string(),
            predictions: "explicit-mechanical-scope".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SessionLifecycle {
    Active,
    Paused { checkpoint_id: Id },
    Completed { checkpoint_id: Id },
    Archived { previous: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkSession {
    pub id: Id,
    pub project_id: Id,
    pub worktree_id: Id,
    pub work_kind: WorkKind,
    pub title: String,
    pub owner_id: Id,
    pub lifecycle: SessionLifecycle,
    pub policy: SessionPolicySnapshot,
    pub revision: Revision,
    pub created_at: Timestamp,
}

/// An ACP agent in AHEAD's curated install catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalAcpAdapter {
    pub id: String,
    pub display_name: String,
    pub installed: bool,
    pub available: bool,
    pub latest_version: Option<String>,
    pub installed_version: Option<String>,
    pub update_available: bool,
    pub prerequisite_note: Option<String>,
}

/// A tracked MCP process declaration awaiting workspace-local approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerDeclaration {
    pub id: String,
    pub declared: bool,
    pub declaration_toml: String,
    pub fingerprint: String,
    pub enabled: bool,
    pub approved: bool,
    pub auto_approve_all: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum McpServerApprovalAction {
    ApproveAndEnable,
    Disable,
    AutoApproveAll,
    ReviewEachCall,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTask {
    pub id: Id,
    pub session_id: Id,
    pub intent: TaskIntent,
    pub work_kind: WorkKind,
    pub title: String,
    #[serde(default)]
    pub objective: String,
    pub parent_task_id: Option<Id>,
    pub learning_arc_id: Option<Id>,
    pub created_at: Timestamp,
    pub completed_at: Option<Timestamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningRecord {
    pub id: Id,
    pub arc_id: Id,
    pub kind: String,
    pub content: String,
    pub source_refs: Vec<RepoPath>,
    pub created_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningArc {
    pub id: Id,
    pub task_id: Id,
    pub mission: String,
    pub current_concept_id: Option<Id>,
    pub state: String,
    pub records: Vec<LearningRecord>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowPhase {
    pub id: String,
    pub title: String,
    pub visit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubIssueRef {
    pub host: String,
    pub owner: String,
    pub repo: String,
    pub issue_number: u64,
    pub issue_node_id: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRecord {
    pub artifact_revision_id: Id,
    pub content_sha256: Sha256,
    pub policy_sha256: Sha256,
    pub human_participant_id: Id,
    pub approved_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkflowState {
    pub revision: Revision,
    pub definition_version: String,
    pub phase: WorkflowPhase,
    pub primary_work_item: Option<GithubIssueRef>,
    pub current_artifact_ids: Vec<Id>,
    pub approvals: Vec<ApprovalRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionParticipantRecord {
    pub participant: Participant,
    pub role: SessionRole,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionView {
    pub session: WorkSession,
    pub task: SessionTask,
    pub learning_arc: Option<LearningArc>,
    pub workflow: WorkflowState,
    pub participants: Vec<SessionParticipantRecord>,
}

/// Resolve exact GitHub handles in a message against this session's people.
/// An unresolved `@` and the editor's `@currentFile` context stay agent text.
pub fn mentioned_participants(
    content: &str,
    participants: &[SessionParticipantRecord],
    sender_id: &str,
) -> Vec<Id> {
    let mut recipients = Vec::new();
    for (index, character) in content.char_indices() {
        if character != '@'
            || content[..index]
                .chars()
                .next_back()
                .is_some_and(|previous| {
                    previous.is_alphanumeric() || previous == '_'
                })
        {
            continue;
        }
        let handle: String = content[index + 1..]
            .chars()
            .take_while(|character| {
                character.is_ascii_alphanumeric() || *character == '-'
            })
            .collect();
        if handle.is_empty() || handle.eq_ignore_ascii_case("currentFile") {
            continue;
        }
        let suffix = &content[index + 1 + handle.len()..];
        if matches!(suffix.chars().next(), Some('_' | '@'))
            || matches!(suffix.chars().next(), Some('.' | '/'))
                && suffix[1..]
                    .chars()
                    .next()
                    .is_some_and(char::is_alphanumeric)
        {
            continue;
        }
        for record in participants {
            if let Participant::Human { id, .. } = &record.participant
                && !id.eq_ignore_ascii_case(sender_id)
                && id.eq_ignore_ascii_case(&handle)
                && !recipients
                    .iter()
                    .any(|recipient: &String| recipient.eq_ignore_ascii_case(id))
            {
                recipients.push(id.clone());
            }
        }
    }
    recipients
}

#[cfg(test)]
#[test]
fn mentions_route_only_exact_other_session_members() {
    let participants = [
        SessionParticipantRecord {
            participant: Participant::Human {
                id: "alice".into(),
                subject: String::new(),
                display_name: "Alice".into(),
            },
            role: SessionRole::Owner,
        },
        SessionParticipantRecord {
            participant: Participant::Human {
                id: "bob".into(),
                subject: String::new(),
                display_name: "Bob".into(),
            },
            role: SessionRole::Editor,
        },
    ];
    assert_eq!(
        mentioned_participants(
            "@BoB, @bob @alice @currentFile @unknown x@bob @bob@example.com @bob.rs",
            &participants,
            "alice"
        ),
        ["bob"]
    );
    assert!(
        mentioned_participants("@currentFile @unknown", &participants, "alice")
            .is_empty()
    );
    assert!(
        mentioned_participants(
            "@bob@example.com @bob.rs @bob_file",
            &participants,
            "alice"
        )
        .is_empty()
    );
}

/// Sidebar metadata; full session detail is loaded with `GetSession`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionListItem {
    pub id: Id,
    pub title: String,
    pub lifecycle: SessionLifecycle,
    pub created_at: Timestamp,
    /// Latest durable chat message, or creation time before the first turn.
    pub updated_at: Timestamp,
    pub backend: Option<String>,
    /// Originating AHEAD session for a delegated external implementation.
    #[serde(default)]
    pub parent_session_id: Option<Id>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayPosition {
    pub line: u32,
    pub col: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayRange {
    pub start: DisplayPosition,
    pub end: DisplayPosition,
}

/// Durable code anchor for threads and presentations
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeAnchor {
    pub id: Id,
    pub session_id: Id,
    /// Who authored the anchored region: a participant id or `ahead`.
    pub actor_id: Id,
    pub path: RepoPath,
    pub range: DisplayRange,
    pub quote_hash: Sha256,
    pub surrounding_context: Option<String>,
}

/// Session discussion attached to a selected code range. The quote and source
/// hash let readers recognize when the file has changed since the comment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeComment {
    pub id: Id,
    pub session_id: Id,
    pub actor_id: Id,
    pub path: RepoPath,
    pub range: DisplayRange,
    pub quote: String,
    pub source_sha256: Sha256,
    pub body: String,
    pub created_at: Timestamp,
    #[serde(default)]
    pub resolved_at: Option<Timestamp>,
    #[serde(default)]
    pub resolved_by: Option<Id>,
}

/// Canonical actor id for edits authored by the AHEAD agent rather than a human.
pub const AHEAD_ACTOR_ID: &str = "ahead";

/// Presentation cue: highlights code without moving the human's caret
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentationCue {
    pub cue_id: Id,
    pub anchor: CodeAnchor,
    pub label: String,
    pub pointer_target: Option<DisplayPosition>,
    pub author_id: Id,
    pub display_duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// An agent request to present verified editor content, move its pointer, or
/// control speech. The editor resolves each code quote against the live buffer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum AgentPresentationAction {
    Present {
        cue_id: Id,
        path: RepoPath,
        quote: String,
        label: String,
        note: String,
    },
    MovePointer {
        cue_id: Id,
        quote: String,
    },
    Clear {
        cue_id: Option<Id>,
    },
    Speak {
        cue_id: Option<Id>,
        text: String,
    },
    StopSpeaking,
}

/// Full-duplex voice frames and events
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceAudioChunk {
    pub voice_session_id: Id,
    pub epoch: u64,
    pub generation: u64,
    pub sequence: u64,
    pub audio_base64: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceTranscriptUpdate {
    pub voice_session_id: Id,
    pub epoch: u64,
    pub generation: u64,
    pub text: String,
    pub is_final: bool,
    pub speaker_id: Id,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceTranscriptSpeaker {
    Human,
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoicePlaybackReceipt {
    pub voice_session_id: Id,
    pub generation: u64,
    pub played_up_to_offset_ms: u64,
    pub completed: bool,
}

/// Provider-relative timing retained with one persisted voice transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceTranscriptTiming {
    pub call_id: Id,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Host-issued identity for one voice connection owned by a managed session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceCallLease {
    pub session_id: Id,
    pub voice_session_id: Id,
    pub call_id: Id,
    pub connection_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VoiceControl {
    InterruptPlayback { generation: u64 },
    SetMicMuted { muted: bool },
    SetSpeakerMuted { muted: bool },
    CancelCodingTask { task_id: Id },
}

/// Fast edit prediction payload
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredictionRequest {
    pub request_id: Id,
    pub session_id: Option<Id>,
    pub path: RepoPath,
    pub cursor: DisplayPosition,
    pub prefix: String,
    pub suffix: String,
    pub work_context: String,
}

/// The managed model selected for the session that requested an inline
/// prediction. `context_window` is present only when it came from provider
/// metadata or an explicit connection setting, never a picker fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredictionModelContext {
    pub provider_id: String,
    pub model_id: String,
    #[serde(default)]
    pub context_window: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredictionResult {
    pub request_id: Id,
    pub replacement: String,
    pub cursor_offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredictionBinding {
    pub version: u32,
    pub request_id: Id,
    pub context_sha256: String,
    pub target_revision: u64,
}

/// A human-accepted FIM insertion, tied to the session and exact prediction
/// context that produced it. The inserted source is represented by a hash so
/// the audit record does not duplicate project code in session history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredictionAcceptance {
    pub id: Id,
    pub session_id: Id,
    pub actor_id: Id,
    pub path: RepoPath,
    pub range: DisplayRange,
    pub binding: PredictionBinding,
    pub model_context: Option<PredictionModelContext>,
    pub accepted_text_sha256: String,
    pub accepted_at: Timestamp,
}

/// Editor context attached to a governed turn: active document version,
/// visible range, selection, and explicit attachments. Mirrors
/// `EditorContext` in `ahead-editor-contracts.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnEditorContext {
    pub active_path: RepoPath,
    pub caret: DisplayPosition,
    pub selection: Option<DisplayRange>,
    pub file_content: String,
    /// Exact selected text captured for a turn without persisting the whole
    /// editor buffer. The selection range still identifies its source lines.
    #[serde(default)]
    pub selected_excerpt: Option<String>,
    pub visible_end: Option<DisplayPosition>,
    pub attached_anchor_ids: Vec<Id>,
    pub attached_files: Vec<TurnContextFile>,
    /// Human-selected excerpts from AHEAD's project or user memory.
    #[serde(default)]
    pub attached_memories: Vec<MemoryExcerpt>,
}

impl TurnEditorContext {
    /// Returns the selected text when the UTF-16 range still maps to this
    /// captured editor snapshot.
    pub fn selected_text(&self) -> Option<&str> {
        let selection = self.selection.as_ref()?;
        if let Some(excerpt) = self.selected_excerpt.as_deref() {
            return (!excerpt.is_empty()).then_some(excerpt);
        }
        let start = byte_offset_at(&self.file_content, selection.start)?;
        let end = byte_offset_at(&self.file_content, selection.end)?;
        self.file_content
            .get(start..end)
            .filter(|text| !text.is_empty())
    }

    /// Drops stale editor-only context before it can affect scope or
    /// instruction resolution. Explicit attachments remain intact.
    pub fn discard_stale_selection(&mut self) -> bool {
        if self.selection.is_none() || self.selected_text().is_some() {
            return false;
        }

        let active_path_is_explicitly_attached = self
            .attached_files
            .iter()
            .any(|file| file.path == self.active_path);
        self.selection = None;
        self.selected_excerpt = None;
        self.caret = DisplayPosition { line: 0, col: 0 };
        self.file_content.clear();
        self.visible_end = None;
        self.attached_anchor_ids.clear();
        if !active_path_is_explicitly_attached {
            self.active_path.clear();
        }
        true
    }
}

fn byte_offset_at(content: &str, position: DisplayPosition) -> Option<usize> {
    let mut line_start = 0;
    let mut line = 0usize;
    for segment in content.split_inclusive('\n') {
        if line == position.line as usize {
            let text = segment.strip_suffix('\n').unwrap_or(segment);
            let mut column = 0;
            for (offset, character) in text.char_indices() {
                if column == position.col as usize {
                    return Some(line_start + offset);
                }
                column += character.len_utf16();
            }
            return (column == position.col as usize)
                .then_some(line_start + text.len());
        }
        line_start += segment.len();
        line += 1;
    }
    (line == position.line as usize
        && position.col == 0
        && (content.ends_with('\n') || content.is_empty()))
    .then_some(content.len())
}

/// A file explicitly attached from the user's computer through the chat
/// composer. The content is captured at attach time so a turn remains
/// deterministic even if the file changes while the harness is running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnContextFile {
    pub path: String,
    pub content: String,
    #[serde(default)]
    pub kind: TurnContextFileKind,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnContextFileKind {
    #[default]
    Full,
    Outline,
    Excerpt,
}

/// Match Zed's point where an explicit file becomes an outline rather than
/// full text. The managed agent also enforces this as an individual item cap.
pub const CHAT_FILE_OUTLINE_THRESHOLD_BYTES: usize = 16 * 1024;
pub const CHAT_CONTEXT_PROMPT_MAX_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryScope {
    Project,
    User,
}

impl MemoryScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::User => "user",
        }
    }
}

/// A bounded, explicitly selected excerpt from a human-readable memory file.
/// `source` is a portable label, never a host-specific absolute path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryExcerpt {
    pub scope: MemoryScope,
    pub source: String,
    pub line: usize,
    pub excerpt: String,
}

pub const MEMORY_DOCUMENT_MAX_BYTES: usize = 32 * 1024;

/// Snapshot of one human-readable memory file for a reviewed replacement.
/// `source` is a portable label, and `sha256` is the optimistic concurrency token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryDocument {
    pub scope: MemoryScope,
    pub source: String,
    pub content: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryWriteResult {
    pub indexed: bool,
    pub warning: Option<String>,
}

#[cfg(test)]
mod turn_editor_context_tests {
    use super::*;

    #[test]
    fn older_turn_contexts_default_to_no_memory_attachments() {
        let older_context = serde_json::json!({
            "active_path": "src/lib.rs",
            "caret": { "line": 0, "col": 0 },
            "selection": null,
            "file_content": "",
            "visible_end": null,
            "attached_anchor_ids": [],
            "attached_files": []
        });

        let context: TurnEditorContext = serde_json::from_value(older_context)
            .expect("older turn context should remain readable");
        assert!(context.attached_memories.is_empty());
    }

    fn turn_context() -> TurnEditorContext {
        TurnEditorContext {
            active_path: "src/main.rs".into(),
            caret: DisplayPosition { line: 1, col: 3 },
            selection: Some(DisplayRange {
                start: DisplayPosition { line: 0, col: 1 },
                end: DisplayPosition { line: 0, col: 3 },
            }),
            file_content: "a😀猫\nnext".into(),
            selected_excerpt: None,
            visible_end: Some(DisplayPosition { line: 3, col: 0 }),
            attached_anchor_ids: vec!["anchor-1".into()],
            attached_files: Vec::new(),
            attached_memories: vec![MemoryExcerpt {
                scope: MemoryScope::Project,
                source: ".ahead/memories/MEMORY.md".into(),
                line: 1,
                excerpt: "remember this".into(),
            }],
        }
    }

    #[test]
    fn selected_text_uses_utf16_columns_and_rejects_stale_ranges() {
        let context = turn_context();
        assert_eq!(context.selected_text(), Some("😀"));

        let mut multiline = context.clone();
        multiline.selection = Some(DisplayRange {
            start: DisplayPosition { line: 0, col: 3 },
            end: DisplayPosition { line: 1, col: 2 },
        });
        assert_eq!(multiline.selected_text(), Some("猫\nne"));

        let mut invalid = context;
        invalid.selection = Some(DisplayRange {
            start: DisplayPosition { line: 0, col: 2 },
            end: DisplayPosition { line: 0, col: 3 },
        });
        assert_eq!(invalid.selected_text(), None);
    }

    #[test]
    fn selected_excerpt_survives_without_the_full_editor_buffer() {
        let mut context = turn_context();
        context.selected_excerpt = context.selected_text().map(str::to_owned);
        context.file_content.clear();
        let restored: TurnEditorContext = serde_json::from_value(
            serde_json::to_value(context).expect("serialize"),
        )
        .expect("restore");
        assert_eq!(restored.selected_text(), Some("😀"));
        assert!(restored.file_content.is_empty());
        assert_eq!(restored.selection, turn_context().selection);
    }

    #[test]
    fn stale_selection_cleanup_removes_implicit_focus_but_keeps_explicit_context() {
        let mut context = turn_context();
        context.selection = Some(DisplayRange {
            start: DisplayPosition { line: 99, col: 0 },
            end: DisplayPosition { line: 99, col: 1 },
        });
        assert!(context.discard_stale_selection());
        assert!(context.active_path.is_empty());
        assert_eq!(context.caret, DisplayPosition { line: 0, col: 0 });
        assert!(context.selection.is_none());
        assert!(context.file_content.is_empty());
        assert!(context.visible_end.is_none());
        assert!(context.attached_anchor_ids.is_empty());
        assert_eq!(context.attached_memories.len(), 1);

        let mut explicitly_attached = turn_context();
        explicitly_attached.selection = Some(DisplayRange {
            start: DisplayPosition { line: 99, col: 0 },
            end: DisplayPosition { line: 99, col: 1 },
        });
        explicitly_attached.attached_files.push(TurnContextFile {
            path: "src/main.rs".into(),
            content: "explicit file contents".into(),
            kind: TurnContextFileKind::Full,
        });
        assert!(explicitly_attached.discard_stale_selection());
        assert_eq!(explicitly_attached.active_path, "src/main.rs");
        assert_eq!(
            explicitly_attached.attached_files[0].content,
            "explicit file contents"
        );
    }
}

/// A current, unsaved editor buffer returned to the managed agent on demand.
/// `path` is workspace-relative; this is not a durable turn attachment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentBufferSnapshot {
    pub path: RepoPath,
    pub content: String,
    pub symbols: Vec<AgentBufferSymbol>,
}

/// Best-effort LSP document-symbol scope for an open editor buffer.
/// Lines use zero-based LSP coordinates and `end_line` is exclusive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentBufferSymbol {
    pub name: String,
    pub start_line: u32,
    pub end_line: u32,
    pub depth: u16,
}

pub const MAX_AGENT_BUFFER_SNAPSHOTS: usize = 128;
pub const MAX_AGENT_BUFFER_SNAPSHOT_BYTES: usize = 8 * 1024 * 1024;
// ponytail: cap per-search LSP fan-out; expand only if representative projects show useful scopes are being missed.
pub const MAX_AGENT_BUFFER_SYMBOL_DOCUMENTS: usize = 16;
pub const MAX_AGENT_BUFFER_SYMBOLS_PER_SNAPSHOT: usize = 128;
pub const MAX_AGENT_BUFFER_SYMBOL_NAME_BYTES: usize = 256;
pub const AGENT_BUFFER_SYMBOL_WIRE_OVERHEAD_BYTES: usize = 64;

pub fn validate_agent_buffer_snapshots(
    buffers: &[AgentBufferSnapshot],
) -> Result<(), String> {
    if buffers.len() > MAX_AGENT_BUFFER_SNAPSHOTS {
        return Err(format!(
            "AHEAD editor has more than {MAX_AGENT_BUFFER_SNAPSHOTS} searchable open buffers"
        ));
    }
    let total_bytes = buffers.iter().fold(0usize, |total, buffer| {
        total
            .saturating_add(buffer.path.len())
            .saturating_add(buffer.content.len())
            .saturating_add(buffer.symbols.iter().fold(0usize, |bytes, symbol| {
                bytes
                    .saturating_add(symbol.name.len())
                    .saturating_add(AGENT_BUFFER_SYMBOL_WIRE_OVERHEAD_BYTES)
            }))
    });
    if buffers.iter().any(|buffer| {
        buffer.symbols.len() > MAX_AGENT_BUFFER_SYMBOLS_PER_SNAPSHOT
            || buffer.symbols.iter().any(|symbol| {
                symbol.name.trim().is_empty()
                    || symbol.name.len() > MAX_AGENT_BUFFER_SYMBOL_NAME_BYTES
                    || symbol.start_line >= symbol.end_line
            })
    }) {
        return Err("AHEAD editor returned invalid document-symbol context".into());
    }
    if total_bytes > MAX_AGENT_BUFFER_SNAPSHOT_BYTES {
        return Err(format!(
            "AHEAD editor buffers exceed the {} MiB search snapshot limit",
            MAX_AGENT_BUFFER_SNAPSHOT_BYTES / (1024 * 1024)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod buffer_snapshot_tests {
    use super::*;

    #[test]
    fn rejects_oversized_batches_and_encodes_failures_separately() {
        let snapshot = AgentBufferSnapshot {
            path: "src/lib.rs".into(),
            content: "unsaved".into(),
            symbols: Vec::new(),
        };
        assert!(validate_agent_buffer_snapshots(&[snapshot.clone()]).is_ok());
        assert!(
            validate_agent_buffer_snapshots(&vec![
                snapshot;
                MAX_AGENT_BUFFER_SNAPSHOTS + 1
            ])
            .is_err()
        );
        assert!(
            validate_agent_buffer_snapshots(&[AgentBufferSnapshot {
                path: "large.rs".into(),
                content: "x".repeat(MAX_AGENT_BUFFER_SNAPSHOT_BYTES),
                symbols: Vec::new(),
            }])
            .is_err()
        );

        let legacy = serde_json::json!({
            "method": "agent_buffer_snapshots_response",
            "params": {
                "session_id": "session",
                "turn_id": "turn",
                "request_id": "request",
                "buffers": []
            }
        });
        let AheadRequest::AgentBufferSnapshotsResponse { buffers, .. } =
            serde_json::from_value(legacy).expect("deserialize older reply")
        else {
            panic!("expected buffer snapshot reply");
        };
        assert!(buffers.is_empty());
        let failed =
            serde_json::to_value(AheadRequest::AgentBufferSnapshotsFailed {
                session_id: "session".into(),
                turn_id: "turn".into(),
                request_id: "request".into(),
                message: "snapshot limit exceeded".into(),
            })
            .expect("serialize failure reply");
        assert_eq!(failed["method"], "agent_buffer_snapshots_failed");
    }

    #[test]
    fn validates_bounded_document_symbol_context() {
        let snapshot = AgentBufferSnapshot {
            path: "src/lib.rs".into(),
            content: "unsaved".into(),
            symbols: vec![AgentBufferSymbol {
                name: "nested_fn".into(),
                start_line: 1,
                end_line: 4,
                depth: 1,
            }],
        };
        assert!(validate_agent_buffer_snapshots(&[snapshot.clone()]).is_ok());

        let mut too_many = snapshot.clone();
        too_many.symbols = vec![
            snapshot.symbols[0].clone();
            MAX_AGENT_BUFFER_SYMBOLS_PER_SNAPSHOT + 1
        ];
        assert!(validate_agent_buffer_snapshots(&[too_many]).is_err());

        let mut invalid_range = snapshot.clone();
        invalid_range.symbols[0].end_line = invalid_range.symbols[0].start_line;
        assert!(validate_agent_buffer_snapshots(&[invalid_range]).is_err());

        let mut oversized_name = snapshot;
        oversized_name.symbols[0].name =
            "x".repeat(MAX_AGENT_BUFFER_SYMBOL_NAME_BYTES + 1);
        assert!(validate_agent_buffer_snapshots(&[oversized_name]).is_err());
    }
}

/// Which harness owns a durable AHEAD conversation.
///
/// AHEAD threads always use the managed, in-process AHEAD harness. External
/// ACP threads are compatibility conversations whose process and model are
/// selected by the external ACP agent configuration.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum HarnessKind {
    #[default]
    Ahead,
    ExternalAcp,
}

/// Explicit mechanical scope: paths plus the human contract artifact the
/// turn may work under. Mirrors `MechanicalScope` in contracts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnMechanicalScope {
    pub scope_id: Id,
    pub instruction: String,
    pub human_contract_artifact_id: Id,
    pub allowed_paths: Vec<RepoPath>,
    pub approved_by: Id,
}

/// Governed turn request for the built-in loop. `turn/start`-compatible
/// subset (`thread_id`, `cwd`, approval/sandbox overrides) plus AHEAD
/// gates (`expected_policy_sha256`, per-turn read-only mode, scope and editor
/// context).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTurnRequestDto {
    pub session_id: Id,
    pub thread_id: Id,
    /// Runtime tier for this durable conversation. AHEAD threads use the
    /// managed internal runtime; external ACP threads use the configured
    /// compatibility agent.
    #[serde(default)]
    pub harness: HarnessKind,
    /// Selected external ACP adapter. Managed AHEAD turns leave this empty.
    pub external_agent_id: Option<String>,
    /// Provider model selected in AHEAD settings for this turn.
    pub model: Option<String>,
    /// Provider id selected in AHEAD settings. The managed AHEAD runtime
    /// receives this as its native `modelProvider`; external ACP adapters may
    /// ignore it.
    pub model_provider: Option<String>,
    /// Endpoint-reported context limit for the selected model. Managed turns
    /// use it as a per-turn model-info override; external ACP adapters may
    /// ignore it.
    #[serde(default)]
    pub model_context_window: Option<u32>,
    /// Optional managed-agent reasoning effort for this turn. `None` clears a
    /// previously selected effort and follows the model's default. External
    /// ACP adapters ignore this value.
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    pub user_message: String,
    /// Host-assembled task and durable work state; separate from the human's
    /// message so retries preserve the exact prompt context.
    #[serde(default)]
    pub session_context: String,
    pub context: TurnEditorContext,
    pub invariants: Vec<String>,
    pub cwd: Option<String>,
    pub expected_policy_sha256: String,
    /// Applies a filesystem read-only sandbox for this managed turn.
    #[serde(default)]
    pub read_only: bool,
    pub scope: Option<TurnMechanicalScope>,
}

/// Work-item status in the side-panel checklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkItemStatus {
    Open,
    InProgress,
    Done,
    Dropped,
}

/// A checklist item owned by a session. Accumulates close-out docs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkItem {
    pub id: Id,
    pub session_id: Id,
    pub title: String,
    pub status: WorkItemStatus,
    pub position: i64,
    pub created_by: Id,
    pub created_at: Timestamp,
    pub closed_at: Option<Timestamp>,
}

/// Append-only event on a work item (note, decision, artifact link, close).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkItemEvent {
    pub id: Id,
    pub item_id: Id,
    pub session_id: Id,
    pub kind: String,
    pub body_markdown: String,
    pub actor_id: Id,
    pub anchor_id: Option<Id>,
    pub artifact_id: Option<Id>,
    pub created_at: Timestamp,
}

/// Close-out doc required (or explicitly skipped with reason) at close.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkItemCloseout {
    pub item_id: Id,
    pub session_id: Id,
    pub summary_markdown: String,
    pub issue_ref: Option<String>,
    pub follow_ups_json: String,
    pub conversation_summary_id: Option<Id>,
    pub closed_at: Timestamp,
}

/// Tracker publish payload (issue update preview).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerPublishPayload {
    pub title: Option<String>,
    pub body_markdown: Option<String>,
    pub state: Option<String>,
}

/// Frozen review snapshot: code tree hash, implementers, findings and a
/// reviewer attestation. Whether the attestation is independent or self-review
/// is recorded for the repository/team policy to interpret; it is not merge
/// authorization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewSnapshotDto {
    pub snapshot_id: Id,
    pub session_id: Id,
    pub code_tree_sha: Sha256,
    pub implementer_ids: Vec<Id>,
    pub findings: Vec<String>,
    pub is_approved: bool,
    pub approved_by: Option<Id>,
    pub approved_at: Option<Timestamp>,
    #[serde(default)]
    pub reviewer_is_implementer: Option<bool>,
}
/// Durable conversation message in a work session's readable history.
/// `status` is one of `streaming`, `complete`, `cancelled` or `failed`; a
/// streamed turn updates the same row in place as deltas arrive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationMessage {
    pub id: Id,
    pub session_id: Id,
    pub turn_id: Id,
    pub sequence: i64,
    /// `human`, `agent`, or `human_to:<comma-separated participant IDs>`.
    /// ponytail: role stores the audience until richer delivery needs a schema migration.
    pub role: String,
    pub actor_id: Id,
    pub content: String,
    pub status: String,
    pub created_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_timing: Option<VoiceTranscriptTiming>,
}

impl ConversationMessage {
    pub fn human_recipient_ids(&self) -> Option<Vec<&str>> {
        self.role
            .strip_prefix("human_to:")
            .map(|recipients| recipients.split(',').collect())
    }
}

/// Stable keyset cursor into one session's visible conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationMessageCursor {
    pub sequence: i64,
    pub message_id: Id,
}

/// Public progress attached to one reply. An explicit empty plan clears a prior plan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTurnActivity {
    pub plan: Option<Vec<AgentPlanEntry>>,
    #[serde(default)]
    pub tool_calls: Vec<AgentToolCall>,
}

/// One bounded, chronological window of durable conversation history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationMessagePage {
    /// Local progress keyed by the turn that produced the reply.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub activity: HashMap<Id, AgentTurnActivity>,
    pub messages: Vec<ConversationMessage>,
    pub has_older: bool,
}

/// Direct connection details shown only while the owner shares an active session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedSessionOffer {
    pub session_id: Id,
    pub address: String,
    /// Base64 DER certificate pinned by joining clients for this share.
    pub certificate: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedBufferSnapshot {
    pub path: RepoPath,
    pub revision: u64,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedBufferEditResult {
    pub applied: bool,
    pub snapshot: SharedBufferSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedPresence {
    pub actor_id: Id,
    pub path: Option<RepoPath>,
    pub line: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedSessionUpdate {
    pub view: SessionView,
    pub messages: Vec<ConversationMessage>,
    #[serde(default)]
    pub code_comments: Vec<CodeComment>,
    #[serde(default)]
    pub terminal_output: String,
    #[serde(default)]
    pub presence: Vec<SharedPresence>,
    pub actor_id: Id,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPlanEntry {
    pub content: String,
    pub status: String,
    pub priority: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentToolCall {
    /// Stable runtime identifier used to update one tool card from pending to
    /// its terminal state. Mirrors Zed's `ToolCallId`-keyed upsert model.
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub status: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPatchFilePreview {
    pub path: RepoPath,
    pub diff: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPatchPreview {
    pub call_id: String,
    pub files: Vec<AgentPatchFilePreview>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCommand {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub input: Option<String>,
}

/// Non-sensitive metadata for one skill available to the managed agent.
/// Skill instructions are loaded by the owning runtime after explicit selection.
/// The source distinguishes same-named skills without exposing their paths.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSkillSource {
    #[default]
    User,
    Project,
    System,
    Admin,
}

impl AgentSkillSource {
    /// Stable scope qualifier inserted in slash commands when names collide.
    pub fn slash_prefix(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Project => "project",
            Self::System => "system",
            Self::Admin => "admin",
        }
    }

    /// Human-readable origin for the skill picker.
    pub fn display_label(self) -> &'static str {
        match self {
            Self::User => "User",
            Self::Project => "Project",
            Self::System => "AHEAD system",
            Self::Admin => "Admin",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSkill {
    pub name: String,
    pub description: String,
    /// Defaults to the user scope for older RPC payloads.
    #[serde(default)]
    pub source: AgentSkillSource,
}

/// Path-free skill metadata and validation status for the managed-agent picker.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSkillCatalog {
    #[serde(default)]
    pub skills: Vec<AgentSkill>,
    /// Number of discovered non-system skill packages rejected during loading.
    #[serde(default)]
    pub skipped_count: usize,
}

#[cfg(test)]
mod agent_skill_tests {
    use super::{AgentSkill, AgentSkillSource};

    #[test]
    fn source_round_trips_and_old_payloads_default_to_user() {
        let legacy: AgentSkill = serde_json::from_value(serde_json::json!({
            "name": "review",
            "description": "Review the current file"
        }))
        .expect("deserialize legacy skill metadata");
        assert_eq!(legacy.source, AgentSkillSource::User);

        let skill = AgentSkill {
            name: "review".into(),
            description: "Review the current file".into(),
            source: AgentSkillSource::Project,
        };
        let encoded = serde_json::to_value(skill).expect("serialize skill metadata");
        assert_eq!(encoded["source"], "project");
    }

    #[test]
    fn slash_prefixes_disambiguate_every_skill_source() {
        assert_eq!(AgentSkillSource::User.slash_prefix(), "user");
        assert_eq!(AgentSkillSource::Project.slash_prefix(), "project");
        assert_eq!(AgentSkillSource::System.slash_prefix(), "system");
        assert_eq!(AgentSkillSource::Admin.slash_prefix(), "admin");
    }
}

/// ACP configuration options advertised for one external-agent session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentConfigOption {
    pub id: String,
    pub name: String,
    pub category: Option<String>,
    pub current_value: AgentConfigOptionValue,
    pub choices: Vec<AgentConfigChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum AgentConfigOptionValue {
    Select(String),
    Boolean(bool),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentConfigChoice {
    pub value: String,
    pub name: String,
}

/// Reasoning effort metadata advertised by the managed runtime for one model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentReasoningEffort {
    pub value: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentReasoningOptions {
    pub default_effort: Option<String>,
    pub supported_efforts: Vec<AgentReasoningEffort>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentAuthMethodType {
    Agent,
    Terminal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentAuthMethod {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub method_type: AgentAuthMethodType,
}

/// User-selected terminal login invocation derived from the installed ACP
/// adapter and its advertised terminal authentication method.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTerminalAuthLaunch {
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub cwd: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentUsage {
    /// Tokens used by the current context, not cumulative billed tokens.
    pub used_tokens: u64,
    /// Effective context limit available to inference after model headroom.
    pub context_window: Option<u64>,
}

/// Durable, non-sensitive UI projection of the latest streamed agent turn.
/// Ephemeral reasoning and pending user-input payloads are intentionally not
/// retained here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AgentRuntimeState {
    #[serde(default)]
    pub turn_id: Option<Id>,
    #[serde(default)]
    pub plan: Vec<AgentPlanEntry>,
    #[serde(default)]
    pub tool_calls: Vec<AgentToolCall>,
    #[serde(default)]
    pub usage: Option<AgentUsage>,
    #[serde(default)]
    pub commands: Vec<AgentCommand>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentUserInputOption {
    pub value: String,
    pub label: String,
    pub description: String,
}

/// Reserved answer key for a managed MCP elicitation's explicit action.
pub const MCP_FORM_ACTION_KEY: &str = "__ahead_mcp_action";
pub const MCP_FORM_SKIP_VALUE: &str = "\u{0000}ahead_mcp_skip";

pub fn validated_mcp_url(raw: &str) -> Option<url::Url> {
    if raw.len() > 4096 || raw.trim() != raw || raw.chars().any(char::is_control) {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentUserInputQuestion {
    pub id: String,
    pub header: String,
    pub question: String,
    #[serde(default)]
    pub external_url: Option<String>,
    pub options: Vec<AgentUserInputOption>,
    pub default_answers: Vec<String>,
    pub allows_other: bool,
    pub is_secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentUserInputRequest {
    pub request_id: String,
    /// Blocking requests pause the model turn until the client answers.
    #[serde(default)]
    pub is_blocking: bool,
    pub questions: Vec<AgentUserInputQuestion>,
}

#[cfg(test)]
mod mcp_url_tests {
    use super::validated_mcp_url;

    #[test]
    fn only_bounded_credential_free_https_urls_can_be_opened() {
        let accepted = validated_mcp_url("https://example.com/connect?state=abc")
            .expect("safe destination");
        assert_eq!(accepted.host_str(), Some("example.com"));
        for rejected in [
            "http://example.com/connect",
            "file:///tmp/token",
            "https://user:pass@example.com/connect",
            "https://example.com/\nconnect",
            " https://example.com/connect",
            "https://",
        ] {
            assert!(validated_mcp_url(rejected).is_none(), "{rejected}");
        }
        assert!(
            validated_mcp_url(&format!("https://example.com/{}", "x".repeat(4096)))
                .is_none()
        );
    }
}

/// Retained phase conversation summary (messages are never deleted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationSummary {
    pub id: Id,
    pub session_id: Id,
    pub phase: String,
    pub summary_markdown: String,
    pub message_id_range: String,
    pub created_at: Timestamp,
}

/// Full session export bundle: everything needed to reconstruct the
/// visible session (conversation, evidence, code versions, issue links)
/// on a clean machine without the original database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionExportBundle {
    pub format_version: String,
    pub exported_at: Timestamp,
    pub session: WorkSession,
    pub task: SessionTask,
    pub learning_arc: Option<LearningArc>,
    pub workflow: WorkflowState,
    pub participants: Vec<SessionParticipantRecord>,
    /// Readable conversation history, separate from model replay history.
    #[serde(default)]
    pub conversation_messages: Vec<ConversationMessage>,
    /// Latest non-sensitive plan, tool cards, usage and command metadata.
    /// Runtime bindings, credentials and pending input are not portable.
    pub agent_runtime_state: AgentRuntimeState,
    pub anchors: Vec<CodeAnchor>,
    #[serde(default)]
    pub code_comments: Vec<CodeComment>,
    pub work_items: Vec<WorkItem>,
    pub work_item_events: Vec<WorkItemEvent>,
    pub work_item_closeouts: Vec<WorkItemCloseout>,
    pub conversation_summaries: Vec<ConversationSummary>,
    pub anchors_note: String,
}

#[cfg(test)]
mod task_tests {
    use super::{TaskIntent, WorkKind};

    #[test]
    fn request_inference_keeps_teaching_separate_from_work_kind() {
        for goal in [
            "Learn how the sample project doubles a number and how its tests work.",
            "Explain how the sample project doubles a number.",
        ] {
            assert_eq!(TaskIntent::infer_from_request(goal), TaskIntent::Teaching);
            assert_eq!(WorkKind::infer_from_request(goal), WorkKind::Investigation);
        }
        let mixed = "Learn how the tests work while we implement this feature";
        assert_eq!(
            TaskIntent::infer_from_request(mixed),
            TaskIntent::Assistance
        );
        assert_eq!(WorkKind::infer_from_request(mixed), WorkKind::ProductChange);
        assert_eq!(
            TaskIntent::infer_from_request(
                "Teach me why this retry path behaves this way"
            ),
            TaskIntent::Teaching
        );
        assert_eq!(
            TaskIntent::infer_from_request(
                "Teach me while we debug this retry path"
            ),
            TaskIntent::Assistance
        );
        assert_eq!(
            WorkKind::infer_from_request("The parser crashes on empty input"),
            WorkKind::CorrectiveDebugging
        );
        assert_eq!(
            WorkKind::infer_from_request("Add retries to the request client"),
            WorkKind::ProductChange
        );
        assert_eq!(
            WorkKind::infer_from_request("Should we use a queue or a stream?"),
            WorkKind::Decision
        );
    }
}

/// RPC requests from UI (ahead-app) to Session Host (ahead-proxy)
#[expect(
    clippy::large_enum_variant,
    reason = "AgentTurnStart/SessionRestore carry DTOs by value for zero-copy serde; boxing adds indirection per turn"
)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum AheadRequest {
    StartWork {
        work_kind: Option<WorkKind>,
        title: String,
        starting_point: String,
        work_item: Option<GithubIssueRef>,
        #[serde(default)]
        harness: Option<HarnessKind>,
        #[serde(default)]
        external_agent_id: Option<String>,
        /// Set only when explicitly handing implementation from an AHEAD session.
        #[serde(default)]
        parent_session_id: Option<Id>,
    },
    /// Lists AHEAD's supported external ACP agents and their install state.
    ListExternalAcpAdapters,
    SetExternalAcpAdapterInstalled {
        adapter_id: String,
        installed: bool,
    },
    /// Lists tracked MCP declarations and their ignored local approval state.
    ListMcpServerDeclarations {
        workspace: PathBuf,
    },
    /// Enables only a current reviewed declaration, or revokes a local approval.
    SetMcpServerApproval {
        workspace: PathBuf,
        server_id: String,
        expected_fingerprint: String,
        action: McpServerApprovalAction,
    },
    GetSession {
        session_id: Id,
    },
    ListSessions,
    /// Returns the current workspace's recently opened indexed files.
    ListRecentWorkspaceFiles,
    /// Records a workspace-relative file as recently opened.
    RecordRecentWorkspaceFile {
        path: RepoPath,
        opened_at: i64,
    },
    ListEditorRecoveries,
    ReadEditorRecovery {
        buffer_id: String,
    },
    WriteEditorRecovery {
        snapshot: crate::file::EditorRecoverySnapshot,
    },
    DiscardSharedRemoteRecovery {
        path: PathBuf,
    },
    /// Searches the current workspace and AHEAD user memory sources.
    SearchMemory {
        query: String,
        limit: usize,
    },
    /// Reads one bounded current AHEAD memory file without exposing its host path.
    ReadMemory {
        scope: MemoryScope,
    },
    /// Appends user-selected content to the exact project or user memory file.
    WriteMemory {
        scope: MemoryScope,
        message_id: Id,
        content: String,
    },
    /// Replaces a reviewed memory document only if its source snapshot is unchanged.
    ReplaceMemory {
        scope: MemoryScope,
        expected_sha256: String,
        content: String,
    },
    /// Hides a durable session from the editor thread rail without deleting
    /// its transcript, work items, anchors, or checkpoints.
    ArchiveSession {
        session_id: Id,
    },
    AdvancePhase {
        session_id: Id,
        expected_revision: Revision,
        target_phase_id: String,
    },
    CreateAnchor {
        session_id: Id,
        path: RepoPath,
        range: DisplayRange,
        quote: String,
    },
    RecordPredictionAcceptance {
        session_id: Id,
        path: RepoPath,
        range: DisplayRange,
        binding: PredictionBinding,
        model_context: Option<PredictionModelContext>,
        accepted_text_sha256: String,
    },
    ListPredictionAcceptances {
        session_id: Id,
    },
    CreateCodeComment {
        session_id: Id,
        path: RepoPath,
        range: DisplayRange,
        quote: String,
        source_sha256: Sha256,
        body: String,
    },
    ListCodeComments {
        session_id: Id,
    },
    ResolveCodeComment {
        session_id: Id,
        comment_id: Id,
    },
    /// Uncommitted attribution anchors on the given paths, across sessions.
    ListAnchorsForPaths {
        paths: Vec<RepoPath>,
    },
    /// Begins a real streamed harness turn. Deltas arrive as
    /// `AheadNotification::AgentMessageDelta`; completion/cancellation arrives
    /// as `AheadNotification::AgentTurnState`.
    AgentTurnStart {
        request: AgentTurnRequestDto,
    },
    /// Cancel the in-flight harness turn for a work session.
    AgentTurnCancel {
        session_id: Id,
    },
    /// Connect an external agent and load its advertised config before a turn.
    AgentSessionPrepare {
        session_id: Id,
    },
    /// Runs one advertised agent-managed ACP authentication method.
    AgentAuthenticate {
        session_id: Id,
        method_id: String,
    },
    /// Returns the configured command for a user-selected terminal auth method.
    AgentTerminalAuthLaunch {
        session_id: Id,
        method_id: String,
    },
    /// Reconnects the ACP agent after a terminal authentication process exits.
    AgentTerminalAuthComplete {
        session_id: Id,
        succeeded: bool,
    },
    /// Change an advertised option on a live external ACP session.
    AgentConfigOptionSet {
        session_id: Id,
        config_id: String,
        value: AgentConfigOptionValue,
    },
    /// Retries a durable failed/cancelled turn after an explicit user action.
    AgentTurnRetry {
        session_id: Id,
        turn_id: Id,
    },
    /// Answers a blocking question raised by the built-in agent loop.
    AgentUserInputAnswer {
        session_id: Id,
        request_id: String,
        answers: HashMap<String, Vec<String>>,
    },
    /// Answers one managed-runtime request for live editor buffers.
    AgentBufferSnapshotsResponse {
        session_id: Id,
        turn_id: Id,
        request_id: String,
        buffers: Vec<AgentBufferSnapshot>,
    },
    /// A separate method so older proxies reject failures instead of treating
    /// an empty buffer list as a successful snapshot.
    AgentBufferSnapshotsFailed {
        session_id: Id,
        turn_id: Id,
        request_id: String,
        message: String,
    },
    /// Acknowledges whether the editor displayed or cleared a managed-agent
    /// presentation after verifying its live source range.
    AgentPresentationResponse {
        session_id: Id,
        turn_id: Id,
        request_id: String,
        applied: bool,
        message: String,
    },
    /// Diagnostic state for the external/managed harness binding.
    HarnessStatus {
        session_id: Id,
    },
    /// Loads a bounded page before the exclusive `(sequence, message_id)` key.
    /// Returned messages are in chronological order.
    ConversationMessagesPage {
        session_id: Id,
        before: Option<ConversationMessageCursor>,
        limit: usize,
    },
    /// Human-only message addressed to currently joined session participants.
    /// The host resolves recipients again before storing it.
    PostHumanMessage {
        session_id: Id,
        content: String,
    },
    /// Persists one finalized voice transcript segment in the session timeline.
    RecordVoiceTranscript {
        session_id: Id,
        call_id: Id,
        segment_id: Id,
        speaker: VoiceTranscriptSpeaker,
        start_ms: u64,
        end_ms: u64,
        content: String,
    },
    StartVoiceCall {
        session_id: Id,
    },
    EndVoiceCall {
        lease: VoiceCallLease,
    },
    ShareSession {
        session_id: Id,
        bind_address: String,
    },
    StopSharingSession {
        session_id: Id,
    },
    PublishSharedTerminal {
        session_id: Id,
        content: String,
    },
    PublishSharedPresence {
        session_id: Id,
        path: Option<RepoPath>,
        line: Option<u32>,
    },
    GetSharedPresence {
        session_id: Id,
    },
    ReadSharedBuffer {
        session_id: Id,
        path: RepoPath,
    },
    ReplaceSharedBuffer {
        session_id: Id,
        path: RepoPath,
        expected_revision: u64,
        content: String,
    },
    AddSessionParticipant {
        session_id: Id,
        user_handle: String,
        role: SessionRole,
    },
    RevokeSessionParticipant {
        session_id: Id,
        user_handle: String,
    },
    JoinSharedSession {
        offer: SharedSessionOffer,
    },
    PollSharedSession {
        session_id: Id,
        after_sequence: i64,
        active_path: Option<RepoPath>,
        active_line: Option<u32>,
    },
    PostSharedHumanMessage {
        session_id: Id,
        content: String,
    },
    StartSharedAgentTurn {
        session_id: Id,
        content: String,
    },
    LeaveSharedSession {
        session_id: Id,
    },
    /// Latest durable presentation state for streamed agent cards.
    AgentRuntimeState {
        session_id: Id,
    },
    /// Discovers managed-runtime skills without persisting their metadata.
    AgentSkills {
        session_id: Id,
        model: Option<String>,
        model_provider: Option<String>,
    },
    /// Returns the managed model's advertised reasoning effort choices.
    AgentReasoningOptions {
        session_id: Id,
        model: String,
        model_provider: Option<String>,
    },
    WorkItemCreate {
        session_id: Id,
        title: String,
    },
    WorkItemList {
        session_id: Id,
    },
    WorkItemSetStatus {
        item_id: Id,
        status: WorkItemStatus,
    },
    WorkItemNote {
        item_id: Id,
        kind: String,
        body_markdown: String,
    },
    WorkItemClose {
        item_id: Id,
        summary_markdown: String,
        issue_ref: Option<String>,
        follow_ups_json: Option<String>,
        skip_reason: Option<String>,
    },
    ConversationSummarize {
        session_id: Id,
        phase: String,
        summary_markdown: String,
        message_id_range: String,
    },
    ConversationList {
        session_id: Id,
    },
    SessionExport {
        session_id: Id,
    },
    SessionRestore {
        bundle: SessionExportBundle,
    },
    ReviewCapture {
        session_id: Id,
        code_tree_sha: Sha256,
        implementer_ids: Vec<Id>,
        findings: Vec<String>,
    },
    ReviewAttest {
        snapshot_id: Id,
        reviewer_id: Id,
    },
    ReviewGet {
        session_id: Id,
    },
    TrackerStage {
        session_id: Id,
        issue: GithubIssueRef,
        payload: TrackerPublishPayload,
        observed_body_sha: String,
    },
    TrackerAuthorize {
        outbox_id: Id,
    },
    TrackerPublish {
        outbox_id: Id,
    },
    TrackerGet {
        outbox_id: Id,
    },
    RequestPrediction {
        request: PredictionRequest,
    },
    VoiceControl {
        session_id: Id,
        call_id: Id,
        connection_epoch: u64,
        control: VoiceControl,
    },
    GitHubAuthStart,
    GitHubAuthPoll {
        device_code: String,
    },
    GitHubAuthSignInWithToken {
        token: String,
    },
    GitHubAuthDetectCli,
    GitHubAuthSignOut,
    GetAuthenticatedUser,
    GetWorkspaceParticipants,
    AddWorkspaceParticipant {
        user_handle: String,
        role: SessionRole,
    },
    RevokeWorkspaceParticipant {
        user_handle: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubUser {
    pub login: String,
    pub id: u64,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub email: Option<String>,
    pub is_authenticated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitHubDeviceCodeResponse {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

/// RPC notifications from Session Host to UI
#[expect(
    clippy::large_enum_variant,
    reason = "SessionUpdated carries SessionView by value; notifications are consumed once, boxing adds indirection"
)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "method", content = "params", rename_all = "snake_case")]
pub enum AheadNotification {
    PredictionContextChanged {
        session_id: Option<Id>,
    },
    SharedBufferChanged {
        session_id: Id,
        snapshot: SharedBufferSnapshot,
        previous_content: String,
    },
    SessionUpdated {
        view: SessionView,
    },
    PresentationCueRevealed {
        cue: PresentationCue,
    },
    PresentationCueDismissed {
        cue_id: Id,
    },
    VoiceTranscript {
        update: VoiceTranscriptUpdate,
    },
    VoiceAudio {
        chunk: VoiceAudioChunk,
    },
    PredictionReady {
        result: PredictionResult,
    },
    /// A streamed chunk of the agent's reply for an in-flight turn.
    AgentMessageDelta {
        session_id: Id,
        turn_id: Id,
        delta: String,
    },
    /// Ephemeral reasoning/thought text for the active turn. It is shown in
    /// the chat but intentionally not added to the durable transcript.
    AgentThoughtDelta {
        session_id: Id,
        turn_id: Id,
        delta: String,
    },
    /// The native runtime compacted conversation context for this turn.
    AgentContextCompacted {
        session_id: Id,
        turn_id: Id,
    },
    /// Turn lifecycle transition (`streaming`, `complete`, `cancelled`,
    /// `failed`) with the durable message it belongs to.
    AgentTurnState {
        session_id: Id,
        turn_id: Id,
        message_id: Id,
        state: String,
    },
    /// A durable conversation message was appended or updated.
    ConversationMessageAdded {
        message: ConversationMessage,
    },
    AgentPlan {
        session_id: Id,
        turn_id: Id,
        entries: Vec<AgentPlanEntry>,
    },
    AgentToolCall {
        session_id: Id,
        turn_id: Id,
        call: AgentToolCall,
    },
    AgentPatchProgress {
        session_id: Id,
        turn_id: Id,
        preview: AgentPatchPreview,
    },
    AgentUsage {
        session_id: Id,
        turn_id: Id,
        usage: AgentUsage,
    },
    AgentUserInputRequested {
        session_id: Id,
        turn_id: Id,
        request: AgentUserInputRequest,
    },
    AgentUserInputCancelled {
        session_id: Id,
        turn_id: Id,
        request_id: Id,
    },
    AgentBufferSnapshotsRequested {
        session_id: Id,
        turn_id: Id,
        request_id: String,
        include_document_symbols: bool,
    },
    AgentPresentationRequested {
        session_id: Id,
        turn_id: Id,
        request_id: String,
        action: AgentPresentationAction,
    },
    AgentModeChanged {
        session_id: Id,
        mode_id: String,
    },
    /// Slash commands advertised by the selected external ACP agent.
    AgentCommandsAvailable {
        session_id: Id,
        commands: Vec<AgentCommand>,
    },
    /// Complete ACP config state for one external-agent session.
    AgentConfigOptionsAvailable {
        session_id: Id,
        options: Vec<AgentConfigOption>,
    },
    /// The external ACP agent requires user authentication before a session can start.
    AgentAuthenticationRequired {
        session_id: Id,
        methods: Vec<AgentAuthMethod>,
    },
    /// Clears the sign-in prompt after authentication and ACP reconnection succeed.
    AgentAuthenticationCleared {
        session_id: Id,
    },
}
