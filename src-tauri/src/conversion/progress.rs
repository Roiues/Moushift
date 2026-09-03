use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

/// Progress report emitted by a converter while it's working.
///
/// Two flavours because not all conversions know their total size up-front:
/// PDF rendering knows the page count, but a streaming parser might not.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ProgressEvent {
    /// Known total: report a ratio in `[0.0, 1.0]`.
    Determinate {
        ratio: f32,
        #[serde(skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
    },
    /// Unknown total: just signal "still working", optionally with a stage
    /// label the UI can show (e.g. "parsing xref table").
    Indeterminate {
        #[serde(skip_serializing_if = "Option::is_none")]
        stage: Option<String>,
    },
}

/// Envelope the scheduler broadcasts to UI subscribers.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressNotification {
    pub task_id: String,
    pub event: ProgressEvent,
    /// Unix millis, for UI-side reorder/stale detection.
    pub timestamp_ms: u64,
}

impl ProgressNotification {
    pub fn new(task_id: String, event: ProgressEvent) -> Self {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        Self {
            task_id,
            event,
            timestamp_ms,
        }
    }
}

/// Handle given to converters so they can publish progress from inside
/// blocking code. Backed by a *bounded* channel with `try_send`: if the
/// consumer (scheduler) falls behind, the converter drops events rather
/// than blocking or growing memory without bound.
///
/// Cheap to clone; safe to share across worker loops.
///
/// The constructor and channel capacity are only used by the scheduler
/// (Phase 3B), so we allow dead_code here until that lands.
#[derive(Clone)]
#[allow(dead_code)]
pub struct ProgressReporter {
    tx: tokio::sync::mpsc::Sender<ProgressEvent>,
}

impl ProgressReporter {
    /// Buffer size for the executor→scheduler channel. 64 events at 60 Hz
    /// covers ~1 second of stalled consumer; beyond that we drop.
    ///
    /// Only used by the scheduler (Phase 3B); allowed as dead_code here.
    #[allow(dead_code)]
    pub(crate) const CHANNEL_CAPACITY: usize = 64;

    /// Only used by the scheduler (Phase 3B); allowed as dead_code here.
    #[allow(dead_code)]
    pub(crate) fn new(tx: tokio::sync::mpsc::Sender<ProgressEvent>) -> Self {
        Self { tx }
    }

    /// A reporter whose events go nowhere. Used by the default
    /// `Converter::convert` implementation so legacy call sites that have
    /// no progress consumer can still run converters that emit events.
    pub fn discarding() -> Self {
        let (tx, _rx) = tokio::sync::mpsc::channel(1);
        // Drop the receiver half; send/try_send will just fail silently.
        drop(_rx);
        Self { tx }
    }

    /// Test-only constructor so unit tests outside the scheduler can build
    /// a reporter from their own channel. Production code should go through
    /// `QueueScheduler`, which owns the channel.
    #[cfg(test)]
    pub(crate) fn new_for_test(tx: tokio::sync::mpsc::Sender<ProgressEvent>) -> Self {
        Self { tx }
    }

    /// Report determinate progress. Ratio is clamped to `[0.0, 1.0]`.
    ///
    /// If the channel is full or the receiver is gone, the event is
    /// dropped silently — progress reporting must never fail the
    /// conversion itself.
    pub fn report(&self, ratio: f32, detail: Option<String>) {
        let event = ProgressEvent::Determinate {
            ratio: ratio.clamp(0.0, 1.0),
            detail,
        };
        let _ = self.tx.try_send(event);
    }

    /// Report indeterminate progress (a stage label).
    pub fn report_stage(&self, stage: impl Into<String>) {
        let event = ProgressEvent::Indeterminate {
            stage: Some(stage.into()),
        };
        let _ = self.tx.try_send(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_event_determinate_serializes_with_kind_tag() {
        let ev = ProgressEvent::Determinate {
            ratio: 0.5,
            detail: Some("5/10".to_string()),
        };
        let json = serde_json::to_value(&ev).unwrap();
        assert_eq!(json["kind"], "determinate");
        assert_eq!(json["ratio"], 0.5);
        assert_eq!(json["detail"], "5/10");
    }

    #[test]
    fn progress_event_indeterminate_omits_missing_stage() {
        let ev = ProgressEvent::Indeterminate { stage: None };
        let json = serde_json::to_value(&ev).unwrap();
        assert_eq!(json["kind"], "indeterminate");
        assert!(json.get("stage").is_none());
    }

    #[test]
    fn progress_reporter_clamps_ratio() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let reporter = ProgressReporter::new(tx);
        reporter.report(1.5, None);
        reporter.report(-0.2, None);
        drop(reporter);

        let first = rx.try_recv().expect("first event");
        let second = rx.try_recv().expect("second event");
        match first {
            ProgressEvent::Determinate { ratio, .. } => assert_eq!(ratio, 1.0),
            _ => panic!("expected determinate"),
        }
        match second {
            ProgressEvent::Determinate { ratio, .. } => assert_eq!(ratio, 0.0),
            _ => panic!("expected determinate"),
        }
    }

    #[tokio::test]
    async fn progress_reporter_drops_when_channel_full() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(2);
        let reporter = ProgressReporter::new(tx);
        // Overfill the channel.
        for i in 0..10 {
            reporter.report(i as f32 / 10.0, None);
        }
        // Only the first 2 events should be buffered; the rest are dropped
        // by try_send without error.
        let mut received = 0;
        while rx.try_recv().is_ok() {
            received += 1;
        }
        assert_eq!(received, 2);
    }

    #[tokio::test]
    async fn progress_notification_has_timestamp() {
        let n = ProgressNotification::new(
            "task-1".to_string(),
            ProgressEvent::Indeterminate { stage: None },
        );
        assert_eq!(n.task_id, "task-1");
        assert!(n.timestamp_ms > 0);
    }
}
