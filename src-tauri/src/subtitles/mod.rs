use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
#[derive(Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub id: String,
    pub source: String,
    pub translation: String,
    pub source_final: bool,
    pub translation_final: bool,
    pub speaker: Option<u64>,
    pub start_ms: Option<u64>,
    pub end_ms: Option<u64>,
}
#[derive(Default)]
pub struct Transcript {
    segments: VecDeque<Segment>,
    parents: HashMap<String, String>,
    seen: HashSet<String>,
    order: VecDeque<String>,
    pending: HashMap<String, Segment>,
}
impl Transcript {
    pub fn rows(&self) -> Vec<Segment> {
        self.segments.iter().cloned().collect()
    }
    fn row(&mut self, id: &str) -> &mut Segment {
        if let Some(i) = self.segments.iter().position(|r| r.id == id) {
            return &mut self.segments[i];
        }
        if self.segments.len() >= 50 {
            if let Some(old) = self.segments.pop_front() {
                self.parents.retain(|_, p| *p != old.id);
            }
        }
        self.segments.push_back(Segment {
            id: id.into(),
            ..Default::default()
        });
        self.segments.back_mut().unwrap()
    }
    pub fn apply(&mut self, v: &Value) -> Option<&Segment> {
        let kind = v["type"].as_str()?;
        if let Some(id) = v["event_id"].as_str() {
            if !self.seen.insert(id.into()) {
                return None;
            }
            self.order.push_back(id.into());
            if self.order.len() > 4096 {
                self.seen.remove(&self.order.pop_front().unwrap());
            }
        }
        if kind == "conversation.item.created" {
            if v.pointer("/item/content/0/type") == Some(&Value::String("input_audio".into())) {
                return None;
            }
            if let (Some(output), Some(source)) = (
                v.pointer("/item/id").and_then(Value::as_str),
                v["previous_item_id"].as_str(),
            ) {
                if self.parents.len() >= 256 && !self.parents.contains_key(output) {
                    self.parents
                        .retain(|_, source| self.segments.iter().any(|row| &row.id == source));
                    if self.parents.len() >= 256 {
                        return None;
                    }
                }
                self.parents.insert(output.into(), source.into());
                if let Some(p) = self.pending.remove(output) {
                    let row = self.row(source);
                    row.translation = p.translation;
                    row.translation_final = p.translation_final;
                    return Some(row);
                }
            }
            return None;
        }
        let id = v["item_id"].as_str()?;
        match kind {
            "input_audio_buffer.speech_started" => {
                let r = self.row(id);
                r.speaker = v["speaker_id"].as_u64();
                r.start_ms = v["audio_start_ms"].as_u64();
            }
            "input_audio_buffer.speech_stopped" => self.row(id).end_ms = v["audio_end_ms"].as_u64(),
            "conversation.item.input_audio_transcription.delta" => {
                let r = self.row(id);
                if !r.source_final && r.source.len() < 65_536 {
                    r.source.push_str(v["delta"].as_str().unwrap_or_default());
                }
            }
            "conversation.item.input_audio_transcription.completed" => {
                let r = self.row(id);
                r.source = v["transcript"].as_str().unwrap_or_default().into();
                r.source_final = true;
            }
            "response.text.delta" | "response.text.done" => {
                let parent = self.parents.get(id).cloned();
                let row = if let Some(parent) = &parent {
                    self.row(parent)
                } else {
                    if self.pending.len() >= 64 && !self.pending.contains_key(id) {
                        return None;
                    }
                    self.pending.entry(id.into()).or_default()
                };
                if kind == "response.text.done" {
                    row.translation = v["text"].as_str().unwrap_or_default().into();
                    row.translation_final = true;
                } else if !row.translation_final && row.translation.len() < 65_536 {
                    row.translation
                        .push_str(v["delta"].as_str().unwrap_or_default());
                }
                return parent
                    .as_ref()
                    .and_then(|parent| self.segments.iter().find(|r| &r.id == parent));
            }
            _ => return None,
        }
        self.segments.iter().find(|row| row.id == id)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn real_events_pair_two_item_ids_and_tolerate_late_link() {
        let events: Vec<Value> = serde_json::from_str(include_str!(
            "../../../tests/fixtures/qwen38-live-1796392761659.json"
        ))
        .unwrap();
        let mut t = Transcript::default();
        let mut link = None;
        for e in &events {
            if e["type"] == "conversation.item.created" && e["previous_item_id"].is_string() {
                link = Some(e);
                continue;
            }
            t.apply(e);
            assert!(t.apply(e).is_none());
        }
        t.apply(link.unwrap());
        let rows = t.rows();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].source_final && rows[0].translation_final);
        assert_eq!(rows[0].speaker, Some(1));
        assert_eq!(rows[0].end_ms, Some(4000));
        assert!(!rows[0].translation.is_empty());
    }
}
