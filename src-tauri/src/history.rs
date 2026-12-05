use crate::{
    audio::Source,
    core::{
        error::{AppError, Result},
        state::AppState,
    },
    database::{Database, GlossaryTerm, SavedSegment, SavedSession},
    qwen::{fail, Config},
    subtitles::Transcript,
};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::State;

pub struct Recording {
    pub epoch: u64,
    pub source: Source,
    pub config: Config,
    pub id: Option<i64>,
    pub started_at: i64,
    started: Instant,
    text: Transcript,
}
impl Recording {
    pub fn new(epoch: u64, source: Source, config: Config) -> Self {
        Self {
            epoch,
            source,
            config,
            id: None,
            started_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64,
            started: Instant::now(),
            text: Transcript::default(),
        }
    }
    pub fn observe(&mut self, db: &mut Database, event: &serde_json::Value) -> Result<()> {
        let Some(segment) = self.text.apply(event).cloned() else {
            return Ok(());
        };
        if matches!(
            event["type"].as_str(),
            Some("response.text.delta" | "conversation.item.input_audio_transcription.delta")
        ) {
            return Ok(());
        }
        db.archive_segment(self, &segment)
    }
    pub fn finish(&self, db: &Database) -> Result<()> {
        db.finish_history(self, self.started.elapsed().as_millis() as i64)
    }
}

#[tauri::command]
pub fn glossary(state: State<AppState>) -> Result<Vec<GlossaryTerm>> {
    state.db.lock().map_err(|_| AppError::State)?.glossary()
}
#[tauri::command]
pub fn save_glossary(state: State<AppState>, terms: Vec<GlossaryTerm>) -> Result<()> {
    state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .save_glossary(terms)
}
#[tauri::command]
pub fn history_enabled(state: State<AppState>) -> Result<bool> {
    Ok(state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .recording_epoch()?
        .is_some())
}
#[tauri::command]
pub fn set_history(state: State<AppState>, enabled: bool) -> Result<()> {
    state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .set_history(enabled)
}
#[tauri::command]
pub fn history_list(state: State<AppState>, query: String) -> Result<Vec<SavedSession>> {
    state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .history_list(&query)
}
#[tauri::command]
pub fn history_detail(state: State<AppState>, id: i64) -> Result<Vec<SavedSegment>> {
    state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .history_detail(id)
}
#[tauri::command]
pub fn delete_history(state: State<AppState>, id: Option<i64>) -> Result<()> {
    state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .delete_history(id)
}
#[derive(serde::Serialize)]
pub struct Export {
    srt: String,
    skipped: usize,
}
fn srt_time(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}
fn srt(segments: &[SavedSegment]) -> Result<Export> {
    use std::fmt::Write;
    let mut srt = String::new();
    let mut count = 0;
    for segment in segments {
        let (Some(start), Some(end)) = (segment.start_ms, segment.end_ms) else {
            continue;
        };
        if end <= start {
            continue;
        }
        let lines = segment.text();
        let lines = lines
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>();
        if lines.is_empty() {
            continue;
        }
        count += 1;
        write!(
            srt,
            "{count}\r\n{} --> {}\r\n{}\r\n\r\n",
            srt_time(start),
            srt_time(end),
            lines.join("\r\n")
        )
        .expect("writing to String is infallible");
    }
    if count == 0 {
        return Err(fail("此会话没有可用于 SRT 的可靠时间戳"));
    }
    Ok(Export {
        srt,
        skipped: segments.len() - count,
    })
}
#[tauri::command]
pub fn export_history(state: State<AppState>, id: i64) -> Result<Export> {
    let segments = state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .history_detail(id)?;
    srt(&segments)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn real_timestamps_survive_archiving_and_export() {
        let mut db = Database::phase3_test_db();
        assert_eq!(db.recording_epoch().unwrap(), None);
        db.set_history(true).unwrap();
        let mut recording = Recording::new(
            db.recording_epoch().unwrap().unwrap(),
            Source::System,
            Config::default(),
        );
        let events: Vec<Value> = serde_json::from_str(include_str!(
            "../../tests/fixtures/qwen38-live-1796392761659.json"
        ))
        .unwrap();
        for event in &events {
            recording.observe(&mut db, event).unwrap();
        }
        recording.finish(&db).unwrap();
        let id = recording.id.unwrap();
        let segment = db.history_detail(id).unwrap();
        assert_eq!(segment.len(), 1);
        assert_eq!(db.history_list("REDACTED").unwrap().len(), 1);
        assert!(db.history_list("%").unwrap().is_empty());
        assert_eq!(segment[0].text(), "[redacted]\n[redacted]");
        let export = srt(&segment).unwrap();
        assert_eq!(
            export.srt,
            "1\r\n00:00:00,000 --> 00:00:04,000\r\n[redacted]\r\n[redacted]\r\n\r\n"
        );

        let no_time = serde_json::json!({
            "type": "conversation.item.input_audio_transcription.completed",
            "item_id": "untimed", "transcript": "untimed"
        });
        recording.observe(&mut db, &no_time).unwrap();
        assert_eq!(srt(&db.history_detail(id).unwrap()).unwrap().skipped, 1);
        db.set_history(false).unwrap();
        db.set_history(true).unwrap();
        recording
            .observe(
                &mut db,
                &serde_json::json!({
                    "type": "conversation.item.input_audio_transcription.completed",
                    "item_id": "disabled", "transcript": "after disable"
                }),
            )
            .unwrap();
        assert_eq!(db.history_detail(id).unwrap().len(), 2);
        db.delete_history(Some(id)).unwrap();
        assert!(db.history_detail(id).unwrap().is_empty());

        let mut ongoing = Recording::new(
            db.recording_epoch().unwrap().unwrap(),
            Source::Microphone,
            Config::default(),
        );
        db.delete_history(None).unwrap();
        ongoing.observe(&mut db, &no_time).unwrap();
        assert!(db.history_list("").unwrap().is_empty());
    }
}
