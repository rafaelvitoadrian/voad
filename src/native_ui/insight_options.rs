use crate::db::editor::{Scope, Suggestion, SuggestionKind};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Options {
    pub delay_ms: u64,
    pub cache_seconds: u64,
    pub columns: bool,
    pub objects: bool,
    pub routines: bool,
    pub keywords: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            delay_ms: 1500,
            cache_seconds: 30,
            columns: true,
            objects: true,
            routines: true,
            keywords: true,
        }
    }
}

impl Options {
    pub(super) fn accepts(&self, candidate: &Suggestion) -> bool {
        match candidate.kind {
            SuggestionKind::Column => self.columns,
            SuggestionKind::Keyword => self.keywords,
            SuggestionKind::Package => self.routines,
            _ => self.objects,
        }
    }
}

#[derive(PartialEq, Eq, Hash)]
pub(super) struct Key(pub String, pub Scope, pub String);

#[derive(Default)]
pub(super) struct Cache(Mutex<HashMap<Key, (Instant, Vec<Suggestion>)>>);

impl Cache {
    pub(super) fn get(&self, key: &Key, seconds: u64) -> Option<Vec<Suggestion>> {
        let cache = self.0.lock().unwrap();
        let (created, entries) = cache.get(key)?;
        (created.elapsed() < Duration::from_secs(seconds)).then(|| entries.clone())
    }

    pub(super) fn insert(&self, key: Key, seconds: u64, candidates: Vec<Suggestion>) {
        if seconds == 0 {
            return;
        }
        let mut cache = self.0.lock().unwrap();
        cache.retain(|_, (created, _)| created.elapsed() < Duration::from_secs(seconds));
        if cache.len() >= 128 && !cache.contains_key(&key) {
            cache.clear();
        }
        cache.insert(key, (Instant::now(), candidates));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabling_cache_and_filtering_columns_does_not_change_cached_metadata() {
        let cache = Cache::default();
        let key = || Key("HR".into(), Scope::Objects, "A".into());
        let candidate = Suggestion {
            name: "ID".into(),
            kind: SuggestionKind::Column,
            detail: String::new(),
        };
        cache.insert(key(), 30, vec![candidate.clone()]);
        assert!(cache.get(&key(), 0).is_none());
        assert_eq!(cache.get(&key(), 30), Some(vec![candidate.clone()]));
        assert!(
            !Options {
                columns: false,
                ..Options::default()
            }
            .accepts(&candidate)
        );
    }
}
