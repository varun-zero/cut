//! Live bidirectional human/agent co-editing event bus and thread-safe `SharedProjectSession`.
//!
//! Every GUI action executes through `SharedProjectSession::execute_as(EditActor::Human, ...)`
//! and every MCP tool call executes through `SharedProjectSession::execute_as(EditActor::Agent { .. }, ...)`.
//! Both emit ordered `CoEditEvent` notifications to all live subscribers and retain a bounded
//! replay ring buffer so GUI panels update immediately on agent edits and MCP agents can
//! subscribe to or poll human edits without losing events.

use crate::bus::{BatchExecutionOutcome, BranchInfo, CheckpointInfo, CommandBus, ExecutionOutcome};
use crate::commands::Command;
use crate::diff::TimelineDiff;
use crate::error::StructuredError;
use crate::model::Timeline;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};

const MAX_EVENT_HISTORY: usize = 1024;

/// Identifies who initiated a timeline mutation or interactive UI state event.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EditActor {
    Human,
    Agent { agent_id: String },
    System,
}

/// Specific payload of a co-editing event broadcast across GUI and MCP agent sessions.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum CoEditEventKind {
    CommandExecuted {
        command_name: String,
        summary: String,
        diff: TimelineDiff,
    },
    BatchExecuted {
        command_count: usize,
        summaries: Vec<String>,
        diff: TimelineDiff,
    },
    Undo {
        diff: TimelineDiff,
    },
    Redo {
        diff: TimelineDiff,
    },
    CheckpointRestored {
        checkpoint_id: String,
        diff: TimelineDiff,
    },
    BranchSwitched {
        branch: String,
        diff: TimelineDiff,
    },
    PlayheadMoved {
        frame: u64,
    },
    SelectionChanged {
        clip_ids: Vec<String>,
    },
}

/// Ordered co-editing event emitted by `CoEditEventBus`.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct CoEditEvent {
    pub seq: u64,
    pub timeline_revision: u64,
    pub actor: EditActor,
    pub kind: CoEditEventKind,
}

#[derive(Debug)]
struct BusInner {
    next_seq: u64,
    timeline_revision: u64,
    history: VecDeque<CoEditEvent>,
    subscribers: Vec<Sender<CoEditEvent>>,
}

/// Live subscription receiver for `CoEditEvent` notifications.
#[derive(Debug)]
pub struct CoEditSubscription {
    rx: Receiver<CoEditEvent>,
}

impl CoEditSubscription {
    /// Drains all currently queued events without blocking (ideal for `egui` frame loops).
    pub fn drain_pending(&self) -> Vec<CoEditEvent> {
        let mut out = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(ev) => out.push(ev),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => break,
            }
        }
        out
    }

    /// Attempts to receive the next event without blocking.
    pub fn try_recv(&self) -> Option<CoEditEvent> {
        self.rx.try_recv().ok()
    }
}

/// Thread-safe fan-out event bus with bounded replay history.
#[derive(Debug, Clone)]
pub struct CoEditEventBus {
    inner: Arc<Mutex<BusInner>>,
}

impl Default for CoEditEventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl CoEditEventBus {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(BusInner {
                next_seq: 1,
                timeline_revision: 0,
                history: VecDeque::with_capacity(128),
                subscribers: Vec::new(),
            })),
        }
    }

    /// Creates a new live subscriber channel receiving all subsequent events.
    #[must_use]
    pub fn subscribe(&self) -> CoEditSubscription {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut guard) = self.inner.lock() {
            guard.subscribers.push(tx);
        }
        CoEditSubscription { rx }
    }

    /// Publishes an event, optionally bumping the timeline revision counter.
    pub fn publish(
        &self,
        actor: EditActor,
        kind: CoEditEventKind,
        mutated_timeline: bool,
    ) -> CoEditEvent {
        let mut guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if mutated_timeline {
            guard.timeline_revision += 1;
        }
        let seq = guard.next_seq;
        guard.next_seq += 1;
        let ev = CoEditEvent {
            seq,
            timeline_revision: guard.timeline_revision,
            actor,
            kind,
        };
        if guard.history.len() >= MAX_EVENT_HISTORY {
            guard.history.pop_front();
        }
        guard.history.push_back(ev.clone());
        guard.subscribers.retain(|tx| tx.send(ev.clone()).is_ok());
        ev
    }

    /// Returns all retained events with `seq > after_seq` (used for MCP polling/replay).
    #[must_use]
    pub fn events_since(&self, after_seq: u64) -> Vec<CoEditEvent> {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard
            .history
            .iter()
            .filter(|e| e.seq > after_seq)
            .cloned()
            .collect()
    }

    /// Returns the latest monotonic event sequence number (0 if no events yet).
    #[must_use]
    pub fn latest_seq(&self) -> u64 {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.next_seq.saturating_sub(1)
    }

    /// Returns the current monotonic timeline mutation revision.
    #[must_use]
    pub fn timeline_revision(&self) -> u64 {
        let guard = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.timeline_revision
    }
}

/// Shared live project session binding a `CommandBus` to a `CoEditEventBus`.
///
/// Both the native GUI (`cut-ui`) and the MCP agent server (`cut-agent`) can hold clones
/// of the same `SharedProjectSession`, guaranteeing atomic state transitions and instant
/// bidirectional event propagation.
#[derive(Debug, Clone)]
pub struct SharedProjectSession {
    bus: Arc<Mutex<CommandBus>>,
    events: CoEditEventBus,
}

impl SharedProjectSession {
    #[must_use]
    pub fn new(timeline: Timeline) -> Self {
        Self {
            bus: Arc::new(Mutex::new(CommandBus::new(timeline))),
            events: CoEditEventBus::new(),
        }
    }

    #[must_use]
    pub fn from_bus(bus: CommandBus) -> Self {
        Self {
            bus: Arc::new(Mutex::new(bus)),
            events: CoEditEventBus::new(),
        }
    }

    #[must_use]
    pub fn events(&self) -> &CoEditEventBus {
        &self.events
    }

    #[must_use]
    pub fn subscribe(&self) -> CoEditSubscription {
        self.events.subscribe()
    }

    /// Clones a consistent snapshot of the current `Timeline`.
    #[must_use]
    pub fn timeline_snapshot(&self) -> Timeline {
        let guard = self
            .bus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.timeline.clone()
    }

    /// Executes a read-only closure against the locked `CommandBus`.
    pub fn with_bus<R>(&self, f: impl FnOnce(&CommandBus) -> R) -> R {
        let guard = self
            .bus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&guard)
    }

    /// Executes a mutable closure against the locked `CommandBus` (used by live MCP co-editing).
    pub fn with_bus_mut<R>(&self, f: impl FnOnce(&mut CommandBus) -> R) -> R {
        let mut guard = self
            .bus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut guard)
    }

    /// Replaces the entire underlying timeline (e.g. crash recovery / file load) and notifies subscribers.
    pub fn replace_timeline(&self, timeline: Timeline, actor: EditActor, reason: impl Into<String>) {
        let diff = {
            let mut guard = self
                .bus
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let diff = crate::diff::compute_diff(&guard.timeline, &timeline);
            *guard = CommandBus::new(timeline);
            diff
        };
        self.events.publish(
            actor,
            CoEditEventKind::CommandExecuted {
                command_name: "load_project".to_string(),
                summary: reason.into(),
                diff,
            },
            true,
        );
    }

    /// Executes a single command as `actor`, emitting a `CoEditEvent` when `!dry_run`.
    pub fn execute_as(
        &self,
        actor: EditActor,
        cmd: &Command,
        dry_run: bool,
        idempotency_key: Option<&str>,
    ) -> Result<ExecutionOutcome, StructuredError> {
        let outcome = {
            let mut guard = self
                .bus
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.execute_with_diff(cmd, dry_run, idempotency_key)?
        };
        if !dry_run && !outcome.idempotent_replay {
            self.events.publish(
                actor,
                CoEditEventKind::CommandExecuted {
                    command_name: cmd.name().to_string(),
                    summary: outcome.summary.clone(),
                    diff: outcome.diff.clone(),
                },
                true,
            );
        }
        Ok(outcome)
    }

    /// Executes an atomic batch of commands as `actor`, emitting a `CoEditEvent` when `!dry_run`.
    pub fn execute_batch_as(
        &self,
        actor: EditActor,
        commands: &[Command],
        dry_run: bool,
        idempotency_key: Option<&str>,
    ) -> Result<BatchExecutionOutcome, StructuredError> {
        let outcome = {
            let mut guard = self
                .bus
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.execute_batch_with_diff(commands, dry_run, idempotency_key)?
        };
        if !dry_run && !outcome.idempotent_replay {
            self.events.publish(
                actor,
                CoEditEventKind::BatchExecuted {
                    command_count: commands.len(),
                    summaries: outcome.summaries.clone(),
                    diff: outcome.diff.clone(),
                },
                true,
            );
        }
        Ok(outcome)
    }

    pub fn undo_as(&self, actor: EditActor) -> Result<TimelineDiff, StructuredError> {
        let diff = {
            let mut guard = self
                .bus
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.undo()?
        };
        self.events
            .publish(actor, CoEditEventKind::Undo { diff: diff.clone() }, true);
        Ok(diff)
    }

    pub fn redo_as(&self, actor: EditActor) -> Result<TimelineDiff, StructuredError> {
        let diff = {
            let mut guard = self
                .bus
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.redo()?
        };
        self.events
            .publish(actor, CoEditEventKind::Redo { diff: diff.clone() }, true);
        Ok(diff)
    }

    pub fn create_checkpoint(&self, label: impl Into<String>) -> Result<CheckpointInfo, StructuredError> {
        let mut guard = self
            .bus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.create_checkpoint(label)
    }

    #[must_use]
    pub fn list_checkpoints(&self) -> Vec<CheckpointInfo> {
        let guard = self
            .bus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.list_checkpoints()
    }

    pub fn restore_checkpoint_as(
        &self,
        actor: EditActor,
        checkpoint_id: &str,
    ) -> Result<TimelineDiff, StructuredError> {
        let diff = {
            let mut guard = self
                .bus
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.restore_checkpoint(checkpoint_id)?
        };
        self.events.publish(
            actor,
            CoEditEventKind::CheckpointRestored {
                checkpoint_id: checkpoint_id.to_string(),
                diff: diff.clone(),
            },
            true,
        );
        Ok(diff)
    }

    pub fn create_branch(
        &self,
        name: impl Into<String>,
        from_checkpoint: Option<&str>,
    ) -> Result<BranchInfo, StructuredError> {
        let mut guard = self
            .bus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.create_branch(name, from_checkpoint)
    }

    #[must_use]
    pub fn list_branches(&self) -> Vec<BranchInfo> {
        let guard = self
            .bus
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.list_branches()
    }

    pub fn switch_branch_as(
        &self,
        actor: EditActor,
        name: &str,
    ) -> Result<TimelineDiff, StructuredError> {
        let diff = {
            let mut guard = self
                .bus
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.switch_branch(name)?
        };
        self.events.publish(
            actor,
            CoEditEventKind::BranchSwitched {
                branch: name.to_string(),
                diff: diff.clone(),
            },
            true,
        );
        Ok(diff)
    }

    /// Publishes a non-mutating playhead move event (e.g. human scrubbing or agent inspecting a frame).
    pub fn notify_playhead(&self, actor: EditActor, frame: u64) -> CoEditEvent {
        self.events
            .publish(actor, CoEditEventKind::PlayheadMoved { frame }, false)
    }

    /// Publishes a non-mutating clip selection event.
    pub fn notify_selection(&self, actor: EditActor, clip_ids: Vec<String>) -> CoEditEvent {
        self.events
            .publish(actor, CoEditEventKind::SelectionChanged { clip_ids }, false)
    }
}
