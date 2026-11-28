use crate::commands::{Command, CommandExecutor};
use crate::diff::{compute_diff, TimelineDiff};
use crate::error::StructuredError;
use crate::model::Timeline;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct ExecutionOutcome {
    pub summary: String,
    pub diff: TimelineDiff,
    pub idempotent_replay: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct BatchExecutionOutcome {
    pub summaries: Vec<String>,
    pub diff: TimelineDiff,
    pub idempotent_replay: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct CheckpointInfo {
    pub id: String,
    pub branch: String,
    pub label: String,
    pub clip_count: usize,
    pub track_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct BranchInfo {
    pub name: String,
    pub active: bool,
    pub clip_count: usize,
    pub track_count: usize,
}

#[derive(Debug, Clone)]
struct CheckpointRecord {
    info: CheckpointInfo,
    snapshot: Timeline,
}

#[derive(Debug, Clone)]
enum IdempotencyReceipt {
    Single(String),
    Batch(Vec<String>),
}

#[derive(Debug, Clone)]
pub struct CommandBus {
    pub timeline: Timeline,
    undo_stack: Vec<Timeline>,
    redo_stack: Vec<Timeline>,
    active_branch: String,
    branches: BTreeMap<String, Timeline>,
    checkpoints: BTreeMap<String, CheckpointRecord>,
    next_checkpoint_id: u64,
    idempotency_keys: BTreeMap<String, IdempotencyReceipt>,
}

impl CommandBus {
    pub fn new(timeline: Timeline) -> Self {
        let mut branches = BTreeMap::new();
        branches.insert("main".to_string(), timeline.clone());
        Self {
            timeline,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_branch: "main".to_string(),
            branches,
            checkpoints: BTreeMap::new(),
            next_checkpoint_id: 1,
            idempotency_keys: BTreeMap::new(),
        }
    }

    pub fn active_branch(&self) -> &str {
        &self.active_branch
    }

    pub fn execute(&mut self, cmd: &Command, dry_run: bool) -> Result<String, StructuredError> {
        self.execute_with_diff(cmd, dry_run, None)
            .map(|o| o.summary)
    }

    pub fn execute_with_diff(
        &mut self,
        cmd: &Command,
        dry_run: bool,
        idempotency_key: Option<&str>,
    ) -> Result<ExecutionOutcome, StructuredError> {
        if let Some(key) = idempotency_key {
            if key.trim().is_empty() {
                return Err(StructuredError::new(
                    "INVALID_IDEMPOTENCY_KEY",
                    "Idempotency key cannot be empty.",
                    "Pass a non-empty idempotency_key string or omit it.",
                ));
            }
            if let Some(receipt) = self.idempotency_keys.get(key) {
                let summary = match receipt {
                    IdempotencyReceipt::Single(s) => s.clone(),
                    IdempotencyReceipt::Batch(list) => list.join("; "),
                };
                return Ok(ExecutionOutcome {
                    summary,
                    diff: TimelineDiff::default(),
                    idempotent_replay: true,
                });
            }
        }

        let mut draft = self.timeline.clone();
        let summary = cmd.apply(&mut draft)?;
        let diff = compute_diff(&self.timeline, &draft);
        if !dry_run {
            self.undo_stack.push(self.timeline.clone());
            self.redo_stack.clear();
            self.timeline = draft;
            self.branches
                .insert(self.active_branch.clone(), self.timeline.clone());
            if let Some(key) = idempotency_key {
                self.idempotency_keys
                    .insert(key.to_string(), IdempotencyReceipt::Single(summary.clone()));
            }
        }
        Ok(ExecutionOutcome {
            summary,
            diff,
            idempotent_replay: false,
        })
    }

    /// Atomic all-or-nothing batch transaction with complete rollback on failure.
    pub fn execute_batch(
        &mut self,
        commands: &[Command],
        dry_run: bool,
    ) -> Result<Vec<String>, StructuredError> {
        self.execute_batch_with_diff(commands, dry_run, None)
            .map(|o| o.summaries)
    }

    pub fn execute_batch_with_diff(
        &mut self,
        commands: &[Command],
        dry_run: bool,
        idempotency_key: Option<&str>,
    ) -> Result<BatchExecutionOutcome, StructuredError> {
        if let Some(key) = idempotency_key {
            if key.trim().is_empty() {
                return Err(StructuredError::new(
                    "INVALID_IDEMPOTENCY_KEY",
                    "Idempotency key cannot be empty.",
                    "Pass a non-empty idempotency_key string or omit it.",
                ));
            }
            if let Some(receipt) = self.idempotency_keys.get(key) {
                let summaries = match receipt {
                    IdempotencyReceipt::Single(s) => vec![s.clone()],
                    IdempotencyReceipt::Batch(list) => list.clone(),
                };
                return Ok(BatchExecutionOutcome {
                    summaries,
                    diff: TimelineDiff::default(),
                    idempotent_replay: true,
                });
            }
        }

        let mut draft = self.timeline.clone();
        let mut summaries = Vec::with_capacity(commands.len());
        for (idx, cmd) in commands.iter().enumerate() {
            match cmd.apply(&mut draft) {
                Ok(s) => summaries.push(s),
                Err(err) => {
                    return Err(StructuredError::new(
                        format!("BATCH_ROLLED_BACK:{}", err.code),
                        format!(
                            "Command #{} failed ({}). Rolled back {} command(s).",
                            idx + 1,
                            err.message,
                            commands.len()
                        ),
                        err.fix_hint,
                    ));
                }
            }
        }
        let diff = compute_diff(&self.timeline, &draft);
        if !dry_run {
            self.undo_stack.push(self.timeline.clone());
            self.redo_stack.clear();
            self.timeline = draft;
            self.branches
                .insert(self.active_branch.clone(), self.timeline.clone());
            if let Some(key) = idempotency_key {
                self.idempotency_keys.insert(
                    key.to_string(),
                    IdempotencyReceipt::Batch(summaries.clone()),
                );
            }
        }
        Ok(BatchExecutionOutcome {
            summaries,
            diff,
            idempotent_replay: false,
        })
    }

    pub fn undo(&mut self) -> Result<TimelineDiff, StructuredError> {
        let prev = self.undo_stack.pop().ok_or_else(|| {
            StructuredError::new(
                "NOTHING_TO_UNDO",
                "Undo history is empty.",
                "Execute a command before calling undo.",
            )
        })?;
        let diff = compute_diff(&self.timeline, &prev);
        self.redo_stack.push(self.timeline.clone());
        self.timeline = prev;
        self.branches
            .insert(self.active_branch.clone(), self.timeline.clone());
        Ok(diff)
    }

    pub fn redo(&mut self) -> Result<TimelineDiff, StructuredError> {
        let next = self.redo_stack.pop().ok_or_else(|| {
            StructuredError::new(
                "NOTHING_TO_REDO",
                "Redo history is empty.",
                "Undo a command before calling redo.",
            )
        })?;
        let diff = compute_diff(&self.timeline, &next);
        self.undo_stack.push(self.timeline.clone());
        self.timeline = next;
        self.branches
            .insert(self.active_branch.clone(), self.timeline.clone());
        Ok(diff)
    }

    pub fn create_checkpoint(
        &mut self,
        label: impl Into<String>,
    ) -> Result<CheckpointInfo, StructuredError> {
        let label = label.into();
        if label.trim().is_empty() {
            return Err(StructuredError::new(
                "INVALID_NAME",
                "Checkpoint label cannot be empty.",
                "Provide a non-empty label for the checkpoint.",
            ));
        }
        let id = format!("cp_{}", self.next_checkpoint_id);
        self.next_checkpoint_id += 1;
        let info = CheckpointInfo {
            id: id.clone(),
            branch: self.active_branch.clone(),
            label,
            clip_count: self.timeline.clips.len(),
            track_count: self.timeline.tracks.len(),
        };
        self.checkpoints.insert(
            id,
            CheckpointRecord {
                info: info.clone(),
                snapshot: self.timeline.clone(),
            },
        );
        Ok(info)
    }

    pub fn list_checkpoints(&self) -> Vec<CheckpointInfo> {
        self.checkpoints.values().map(|r| r.info.clone()).collect()
    }

    pub fn restore_checkpoint(
        &mut self,
        checkpoint_id: &str,
    ) -> Result<TimelineDiff, StructuredError> {
        let snapshot = self
            .checkpoints
            .get(checkpoint_id)
            .map(|r| r.snapshot.clone())
            .ok_or_else(|| {
                StructuredError::new(
                    "CHECKPOINT_NOT_FOUND",
                    format!("Checkpoint '{checkpoint_id}' not found."),
                    "Call checkpoint/list to inspect available checkpoint IDs.",
                )
            })?;
        let diff = compute_diff(&self.timeline, &snapshot);
        self.undo_stack.push(self.timeline.clone());
        self.redo_stack.clear();
        self.timeline = snapshot;
        self.branches
            .insert(self.active_branch.clone(), self.timeline.clone());
        Ok(diff)
    }

    pub fn diff_checkpoint(&self, checkpoint_id: &str) -> Result<TimelineDiff, StructuredError> {
        let record = self.checkpoints.get(checkpoint_id).ok_or_else(|| {
            StructuredError::new(
                "CHECKPOINT_NOT_FOUND",
                format!("Checkpoint '{checkpoint_id}' not found."),
                "Call checkpoint/list to inspect available checkpoint IDs.",
            )
        })?;
        Ok(compute_diff(&record.snapshot, &self.timeline))
    }

    pub fn create_branch(
        &mut self,
        name: impl Into<String>,
        from_checkpoint: Option<&str>,
    ) -> Result<BranchInfo, StructuredError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(StructuredError::new(
                "INVALID_NAME",
                "Branch name cannot be empty.",
                "Provide a non-empty branch name.",
            ));
        }
        if self.branches.contains_key(&name) {
            return Err(StructuredError::new(
                "BRANCH_EXISTS",
                format!("Branch '{name}' already exists."),
                "Choose a different branch name or call branch/switch.",
            ));
        }
        let base = match from_checkpoint {
            Some(cp_id) => self
                .checkpoints
                .get(cp_id)
                .map(|r| r.snapshot.clone())
                .ok_or_else(|| {
                    StructuredError::new(
                        "CHECKPOINT_NOT_FOUND",
                        format!("Checkpoint '{cp_id}' not found."),
                        "Call checkpoint/list to inspect available checkpoint IDs.",
                    )
                })?,
            None => self.timeline.clone(),
        };
        let info = BranchInfo {
            name: name.clone(),
            active: false,
            clip_count: base.clips.len(),
            track_count: base.tracks.len(),
        };
        self.branches.insert(name, base);
        Ok(info)
    }

    pub fn list_branches(&self) -> Vec<BranchInfo> {
        self.branches
            .iter()
            .map(|(name, tl)| BranchInfo {
                name: name.clone(),
                active: name == &self.active_branch,
                clip_count: tl.clips.len(),
                track_count: tl.tracks.len(),
            })
            .collect()
    }

    pub fn switch_branch(&mut self, name: &str) -> Result<TimelineDiff, StructuredError> {
        let target = self.branches.get(name).cloned().ok_or_else(|| {
            StructuredError::new(
                "BRANCH_NOT_FOUND",
                format!("Branch '{name}' not found."),
                "Call branch/list to inspect available branches.",
            )
        })?;
        self.branches
            .insert(self.active_branch.clone(), self.timeline.clone());
        let diff = compute_diff(&self.timeline, &target);
        self.undo_stack.push(self.timeline.clone());
        self.redo_stack.clear();
        self.active_branch = name.to_string();
        self.timeline = target;
        Ok(diff)
    }

    pub fn diff_branches(&self, from: &str, to: &str) -> Result<TimelineDiff, StructuredError> {
        let from_tl = self.branches.get(from).ok_or_else(|| {
            StructuredError::new(
                "BRANCH_NOT_FOUND",
                format!("Branch '{from}' not found."),
                "Call branch/list to inspect available branches.",
            )
        })?;
        let to_tl = self.branches.get(to).ok_or_else(|| {
            StructuredError::new(
                "BRANCH_NOT_FOUND",
                format!("Branch '{to}' not found."),
                "Call branch/list to inspect available branches.",
            )
        })?;
        Ok(compute_diff(from_tl, to_tl))
    }

    pub fn command_json_schema() -> schemars::schema::RootSchema {
        schemars::schema_for!(Command)
    }
}
