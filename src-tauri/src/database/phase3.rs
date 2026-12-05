use super::Database;
use crate::{core::error::Result, qwen, subtitles::Segment};
use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlossaryTerm {
    source_term: String,
    target_term: String,
    target_language: String,
    enabled: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSession {
    id: i64,
    audio_source: String,
    target_language: String,
    started_at: i64,
    segment_count: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSegment {
    item_id: String,
    source: String,
    translation: String,
    pub start_ms: Option<u64>,
    pub end_ms: Option<u64>,
}
impl SavedSegment {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            item_id: row.get(0)?,
            source: row.get(1)?,
            translation: row.get(2)?,
            start_ms: row
                .get::<_, Option<i64>>(3)?
                .and_then(|v| u64::try_from(v).ok()),
            end_ms: row
                .get::<_, Option<i64>>(4)?
                .and_then(|v| u64::try_from(v).ok()),
        })
    }
    pub fn text(&self) -> String {
        [&self.source, &self.translation]
            .into_iter()
            .filter(|text| !text.trim().is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Database {
    pub fn glossary(&self) -> Result<Vec<GlossaryTerm>> {
        let mut query = self.0.prepare("SELECT source_term,translated_term,target_language,enabled FROM glossary_terms ORDER BY target_language,source_term")?;
        let rows = query.query_map([], |row| {
            Ok(GlossaryTerm {
                source_term: row.get(0)?,
                target_term: row.get(1)?,
                target_language: row.get(2)?,
                enabled: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn save_glossary(&mut self, mut terms: Vec<GlossaryTerm>) -> Result<()> {
        let mut keys = HashSet::new();
        for term in &mut terms {
            term.source_term = term.source_term.trim().into();
            term.target_term = term.target_term.trim().into();
            if term.source_term.is_empty()
                || term.target_term.is_empty()
                || !qwen::LANGUAGES.contains(&term.target_language.as_str())
            {
                return Err(qwen::fail("每条热词需要填写原词、译词及有效的目标语言"));
            }
            if !keys.insert((term.target_language.clone(), term.source_term.clone())) {
                return Err(qwen::fail("同一目标语言下的原词不能重复"));
            }
        }
        let tx = self.0.transaction()?;
        tx.execute("DELETE FROM glossary_terms", [])?;
        for term in terms {
            tx.execute("INSERT INTO glossary_terms (source_term,translated_term,target_language,enabled) VALUES (?1,?2,?3,?4)",
                params![term.source_term, term.target_term, term.target_language, term.enabled])?;
        }
        tx.commit()?;
        Ok(())
    }
    pub fn phrases(&self, target: &str) -> Result<BTreeMap<String, String>> {
        let mut query = self.0.prepare("SELECT source_term,translated_term FROM glossary_terms WHERE enabled AND target_language=?1")?;
        let rows = query.query_map([target], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn recording_epoch(&self) -> Result<Option<u64>> {
        Ok(self
            .get::<bool>("save_history")?
            .unwrap_or(false)
            .then_some(self.1))
    }
    pub fn set_history(&mut self, enabled: bool) -> Result<()> {
        self.set("save_history", &enabled)?;
        if !enabled {
            self.1 += 1;
        }
        Ok(())
    }
    pub fn archive_segment(
        &mut self,
        recording: &mut crate::history::Recording,
        segment: &Segment,
    ) -> Result<()> {
        if self.1 != recording.epoch {
            return Ok(());
        }
        let source = if segment.source_final {
            segment.source.trim()
        } else {
            ""
        };
        let translation = if segment.translation_final {
            segment.translation.trim()
        } else {
            ""
        };
        if source.is_empty() && translation.is_empty() {
            return Ok(());
        }
        let tx = self.0.transaction()?;
        let id = match recording.id {
            Some(id) => id,
            None => {
                tx.execute("INSERT INTO subtitle_sessions (audio_source,target_language,model_id,region,started_at) VALUES (?1,?2,?3,?4,?5)",
                    params![recording.source.label(), recording.config.target_language, recording.config.model, recording.config.region, recording.started_at])?;
                tx.last_insert_rowid()
            }
        };
        let sql_integer = |value: Option<u64>| value.and_then(|v| i64::try_from(v).ok());
        tx.execute("INSERT INTO subtitle_segments (session_id,provider_item_id,source_text,translated_text,speaker_id,start_time_ms,end_time_ms)
            SELECT ?1,?2,?3,?4,?5,?6,?7 WHERE EXISTS(SELECT 1 FROM subtitle_sessions WHERE id=?1)
            ON CONFLICT(session_id,provider_item_id) DO UPDATE SET
            source_text=COALESCE(NULLIF(excluded.source_text,''),source_text),
            translated_text=COALESCE(NULLIF(excluded.translated_text,''),translated_text),
            speaker_id=COALESCE(excluded.speaker_id,speaker_id),
            start_time_ms=COALESCE(excluded.start_time_ms,start_time_ms),
            end_time_ms=COALESCE(excluded.end_time_ms,end_time_ms)",
            params![id, segment.id, source, translation, sql_integer(segment.speaker), sql_integer(segment.start_ms), sql_integer(segment.end_ms)])?;
        tx.commit()?;
        recording.id = Some(id);
        Ok(())
    }
    pub fn finish_history(
        &self,
        recording: &crate::history::Recording,
        duration_ms: i64,
    ) -> Result<()> {
        if let Some(id) = recording.id.filter(|_| self.1 == recording.epoch) {
            self.0.execute(
                "UPDATE subtitle_sessions SET ended_at=unixepoch(), duration_ms=?2 WHERE id=?1",
                params![id, duration_ms],
            )?;
        }
        Ok(())
    }
    pub fn history_list(&self, filter: &str) -> Result<Vec<SavedSession>> {
        let mut query = self.0.prepare(
            "SELECT s.id,s.audio_source,s.target_language,s.started_at,COUNT(p.id)
            FROM subtitle_sessions s JOIN subtitle_segments p ON s.id=p.session_id
            WHERE ?1='' OR EXISTS (SELECT 1 FROM subtitle_segments t WHERE t.session_id=s.id
                AND (instr(lower(t.source_text),lower(?1))>0 OR instr(lower(t.translated_text),lower(?1))>0))
            GROUP BY s.id ORDER BY s.id DESC",
        )?;
        let rows = query.query_map([filter.trim()], |row| {
            Ok(SavedSession {
                id: row.get(0)?,
                audio_source: row.get(1)?,
                target_language: row.get(2)?,
                started_at: row.get(3)?,
                segment_count: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn history_detail(&self, id: i64) -> Result<Vec<SavedSegment>> {
        let mut query = self.0.prepare(
            "SELECT provider_item_id,source_text,translated_text,start_time_ms,end_time_ms FROM subtitle_segments
            WHERE session_id=?1 ORDER BY start_time_ms IS NULL,start_time_ms,id",
        )?;
        let rows = query.query_map([id], SavedSegment::read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn delete_history(&mut self, id: Option<i64>) -> Result<()> {
        if let Some(id) = id {
            self.0
                .execute("DELETE FROM subtitle_sessions WHERE id=?1", [id])?;
        } else {
            self.0.execute("DELETE FROM subtitle_sessions", [])?;
            self.1 += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glossary_only_sends_enabled_terms_for_the_requested_language() {
        let mut db = Database::phase3_test_db();
        db.save_glossary(vec![
            GlossaryTerm {
                source_term: " Windows ".into(),
                target_term: "视窗".into(),
                target_language: "zh".into(),
                enabled: true,
            },
            GlossaryTerm {
                source_term: "Windows".into(),
                target_term: "Fenster".into(),
                target_language: "de".into(),
                enabled: true,
            },
            GlossaryTerm {
                source_term: "App".into(),
                target_term: "应用".into(),
                target_language: "zh".into(),
                enabled: false,
            },
        ])
        .unwrap();
        assert_eq!(db.glossary().unwrap().len(), 3);
        assert_eq!(
            db.phrases("zh").unwrap(),
            BTreeMap::from([("Windows".into(), "视窗".into())])
        );
    }
}
