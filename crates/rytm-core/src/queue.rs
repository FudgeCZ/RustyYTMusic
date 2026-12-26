use crate::models::{RepeatMode, Track};
use rand::seq::SliceRandom;
use std::collections::VecDeque;

/// Spotify-style 2-tier Playback Queue with YTMusic Autoplay Radio support.
///
/// Tier 1 (`priority_queue`): Tracks explicitly added via "Add to Queue" or "Play Next".
///   Always play ahead of the context queue.
/// Tier 2 (`context_queue`): Remaining tracks from the active album, playlist, search, or radio.
#[derive(Debug, Clone)]
pub struct PlaybackQueue {
    pub history: Vec<Track>,
    pub current: Option<Track>,
    pub priority_queue: VecDeque<Track>,
    pub context_queue: VecDeque<Track>,
    pub context_label: Option<String>,
    /// Original ordered context tracks (used to restore order when un-shuffling)
    original_context: Vec<Track>,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    pub autoplay_radio: bool,
}

impl Default for PlaybackQueue {
    fn default() -> Self {
        Self {
            history: Vec::new(),
            current: None,
            priority_queue: VecDeque::new(),
            context_queue: VecDeque::new(),
            context_label: None,
            original_context: Vec::new(),
            shuffle: false,
            repeat: RepeatMode::Off,
            autoplay_radio: true,
        }
    }
}

impl PlaybackQueue {
    /// Start playing a single track, replacing context queue (keeps explicit priority queue intact like Spotify).
    pub fn play_track(&mut self, track: Track, context_label: Option<String>) {
        if let Some(prev) = self.current.take() {
            self.push_history(prev);
        }
        self.current = Some(track);
        self.context_queue.clear();
        self.original_context.clear();
        self.context_label = context_label;
    }

    /// Start playing from a list (album/playlist/search) at `start_index`.
    pub fn play_context(&mut self, tracks: Vec<Track>, start_index: usize, label: Option<String>) {
        if tracks.is_empty() {
            return;
        }
        let idx = start_index.min(tracks.len() - 1);
        if let Some(prev) = self.current.take() {
            self.push_history(prev);
        }

        self.original_context = tracks.clone();
        self.context_label = label;
        let chosen = tracks[idx].clone();
        self.current = Some(chosen);

        let mut remaining: Vec<Track> = tracks
            .into_iter()
            .enumerate()
            .filter_map(|(i, t)| if i > idx { Some(t) } else { None })
            .collect();

        if self.shuffle {
            // In shuffle mode, include tracks before idx as well so the whole playlist shuffles
            let mut all_others: Vec<Track> = self
                .original_context
                .iter()
                .enumerate()
                .filter_map(|(i, t)| if i != idx { Some(t.clone()) } else { None })
                .collect();
            let mut rng = rand::rng();
            all_others.shuffle(&mut rng);
            remaining = all_others;
        }

        self.context_queue = VecDeque::from(remaining);
    }

    /// Appends a track to Tier 1 ("Next in Queue" — Spotify behavior).
    pub fn add_to_queue(&mut self, track: Track) {
        self.priority_queue.push_back(track);
    }

    /// Prepends a track to the front of Tier 1 ("Play Next").
    pub fn play_next(&mut self, track: Track) {
        self.priority_queue.push_front(track);
    }

    /// Append autoplay/radio tracks to context queue without duplicating existing, queued, or history video IDs.
    pub fn append_radio_tracks(&mut self, tracks: Vec<Track>) {
        let cur_id = self.current.as_ref().map(|t| t.video_id.as_str());
        for track in tracks {
            let dup = cur_id == Some(track.video_id.as_str())
                || self
                    .context_queue
                    .iter()
                    .any(|t| t.video_id == track.video_id)
                || self
                    .priority_queue
                    .iter()
                    .any(|t| t.video_id == track.video_id)
                || self.history.iter().any(|t| t.video_id == track.video_id);
            if !dup {
                self.context_queue.push_back(track);
            }
        }
    }

    pub fn clear_priority(&mut self) {
        self.priority_queue.clear();
    }

    pub fn remove_priority(&mut self, index: usize) {
        if index < self.priority_queue.len() {
            self.priority_queue.remove(index);
        }
    }

    pub fn move_priority(&mut self, from: usize, to: usize) {
        if from >= self.priority_queue.len() || to >= self.priority_queue.len() || from == to {
            return;
        }
        if let Some(item) = self.priority_queue.remove(from) {
            self.priority_queue.insert(to, item);
        }
    }

    pub fn remove_context(&mut self, index: usize) {
        if index < self.context_queue.len() {
            self.context_queue.remove(index);
        }
    }

    /// Jump directly to a previously played item in `history`.
    /// Moves the current track and any later history items back to the front of `context_queue`.
    pub fn jump_to_history(&mut self, history_index: usize) -> Option<&Track> {
        if history_index >= self.history.len() {
            return None;
        }
        if let Some(cur) = self.current.take() {
            self.context_queue.push_front(cur);
        }
        let later: Vec<Track> = self.history.drain((history_index + 1)..).collect();
        for skipped in later.into_iter().rev() {
            self.context_queue.push_front(skipped);
        }
        self.current = self.history.pop();
        self.current.as_ref()
    }

    /// Jump directly to an item in the priority queue.
    pub fn jump_to_priority(&mut self, index: usize) -> Option<&Track> {
        if index >= self.priority_queue.len() {
            return None;
        }
        if let Some(prev) = self.current.take() {
            self.push_history(prev);
        }
        for _ in 0..index {
            if let Some(skipped) = self.priority_queue.pop_front() {
                self.push_history(skipped);
            }
        }
        self.current = self.priority_queue.pop_front();
        self.current.as_ref()
    }

    /// Jump directly to an item in the context queue.
    pub fn jump_to_context(&mut self, index: usize) -> Option<&Track> {
        if index >= self.context_queue.len() {
            return None;
        }
        if let Some(prev) = self.current.take() {
            self.push_history(prev);
        }
        for _ in 0..index {
            if let Some(skipped) = self.context_queue.pop_front() {
                self.push_history(skipped);
            }
        }
        self.current = self.context_queue.pop_front();
        self.current.as_ref()
    }

    /// Peek the track that will play next (for gapless pre-buffering / crossfade).
    pub fn peek_next(&self) -> Option<&Track> {
        if self.repeat == RepeatMode::One {
            return self.current.as_ref();
        }
        if let Some(t) = self.priority_queue.front() {
            return Some(t);
        }
        if let Some(t) = self.context_queue.front() {
            return Some(t);
        }
        if self.repeat == RepeatMode::All {
            if !self.original_context.is_empty() {
                return self.original_context.first();
            }
            return self.current.as_ref();
        }
        None
    }

    /// Advance to the next track. `manual` indicates user pressed Next (overrides Repeat One).
    pub fn next_track(&mut self, manual: bool) -> Option<&Track> {
        if !manual && self.repeat == RepeatMode::One && self.current.is_some() {
            return self.current.as_ref();
        }

        if let Some(next) = self.priority_queue.pop_front() {
            if let Some(prev) = self.current.take() {
                self.push_history(prev);
            }
            self.current = Some(next);
            return self.current.as_ref();
        }

        if let Some(next) = self.context_queue.pop_front() {
            if let Some(prev) = self.current.take() {
                self.push_history(prev);
            }
            self.current = Some(next);
            return self.current.as_ref();
        }

        if self.repeat == RepeatMode::All {
            if !self.original_context.is_empty() {
                // Keep index 0 deterministic so `peek_next()` / preloading matches `next_track()`.
                // Shuffle only the remaining tail when shuffle is enabled.
                let mut list = self.original_context.clone();
                let first = list.remove(0);
                if self.shuffle {
                    let mut rng = rand::rng();
                    list.shuffle(&mut rng);
                }
                if let Some(prev) = self.current.take() {
                    self.push_history(prev);
                }
                self.current = Some(first);
                self.context_queue = VecDeque::from(list);
                return self.current.as_ref();
            } else if self.current.is_some() {
                return self.current.as_ref();
            }
        }

        None
    }

    /// Go to previous track. Returns `PrevAction::RestartCurrent` if `elapsed_ms > 3000`.
    pub fn prev_track(&mut self, elapsed_ms: u64) -> PrevAction {
        if elapsed_ms > 3000 && self.current.is_some() {
            return PrevAction::RestartCurrent;
        }
        if let Some(prev) = self.history.pop() {
            if let Some(cur) = self.current.take() {
                self.context_queue.push_front(cur);
            }
            self.current = Some(prev);
            PrevAction::SwitchedTrack
        } else if self.current.is_some() {
            PrevAction::RestartCurrent
        } else {
            PrevAction::Empty
        }
    }

    /// Toggle shuffle preserving original context order for clean un-shuffling.
    pub fn toggle_shuffle(&mut self) -> bool {
        self.set_shuffle(!self.shuffle);
        self.shuffle
    }

    pub fn set_shuffle(&mut self, enabled: bool) {
        if self.shuffle == enabled {
            return;
        }
        self.shuffle = enabled;
        if enabled {
            let mut items: Vec<Track> = self.context_queue.drain(..).collect();
            let mut rng = rand::rng();
            items.shuffle(&mut rng);
            self.context_queue = VecDeque::from(items);
        } else if !self.original_context.is_empty() {
            if let Some(cur) = &self.current {
                if let Some(pos) = self
                    .original_context
                    .iter()
                    .position(|t| t.video_id == cur.video_id)
                {
                    let rest: Vec<Track> = self.original_context[pos + 1..].to_vec();
                    self.context_queue = VecDeque::from(rest);
                } else {
                    // Current track came from priority/radio queue: keep remaining original context
                    // items not already in history in their original order.
                    let played: std::collections::HashSet<&str> =
                        self.history.iter().map(|t| t.video_id.as_str()).collect();
                    let rest: Vec<Track> = self
                        .original_context
                        .iter()
                        .filter(|t| !played.contains(t.video_id.as_str()))
                        .cloned()
                        .collect();
                    self.context_queue = VecDeque::from(rest);
                }
            }
        }
    }

    pub fn cycle_repeat(&mut self) -> RepeatMode {
        self.repeat = self.repeat.cycle();
        self.repeat
    }

    pub fn needs_radio_refill(&self) -> bool {
        self.autoplay_radio
            && self.current.is_some()
            && self.priority_queue.is_empty()
            && self.context_queue.len() <= 2
            && self.repeat == RepeatMode::Off
    }

    fn push_history(&mut self, track: Track) {
        self.history.push(track);
        if self.history.len() > 100 {
            self.history.remove(0);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrevAction {
    RestartCurrent,
    SwitchedTrack,
    Empty,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LikeStatus, MusicVideoType};

    fn dummy_track(id: &str) -> Track {
        Track {
            video_id: id.to_string(),
            counterpart_video_id: None,
            title: format!("Song {id}"),
            artists: vec![],
            album: None,
            duration_ms: 180_000,
            thumbnail_url: None,
            is_explicit: false,
            like_status: LikeStatus::Indifferent,
            loudness_db: None,
            video_type: MusicVideoType::AtvSong,
            playlist_set_video_id: None,
            offline_path: None,
        }
    }

    #[test]
    fn priority_queue_plays_before_context_queue() {
        let mut q = PlaybackQueue::default();
        q.play_context(
            vec![dummy_track("1"), dummy_track("2"), dummy_track("3")],
            0,
            Some("Album".into()),
        );
        assert_eq!(q.current.as_ref().unwrap().video_id, "1");

        q.add_to_queue(dummy_track("P1"));
        q.add_to_queue(dummy_track("P2"));
        q.play_next(dummy_track("P0"));

        assert_eq!(q.next_track(false).unwrap().video_id, "P0");
        assert_eq!(q.next_track(false).unwrap().video_id, "P1");
        assert_eq!(q.next_track(false).unwrap().video_id, "P2");
        assert_eq!(q.next_track(false).unwrap().video_id, "2");
        assert_eq!(q.next_track(false).unwrap().video_id, "3");
        assert!(q.next_track(false).is_none());
    }

    #[test]
    fn prev_track_restarts_after_3s_and_switches_before() {
        let mut q = PlaybackQueue::default();
        q.play_context(vec![dummy_track("A"), dummy_track("B")], 0, None);
        q.next_track(false);
        assert_eq!(q.current.as_ref().unwrap().video_id, "B");

        assert_eq!(q.prev_track(5000), PrevAction::RestartCurrent);
        assert_eq!(q.current.as_ref().unwrap().video_id, "B");

        assert_eq!(q.prev_track(1000), PrevAction::SwitchedTrack);
        assert_eq!(q.current.as_ref().unwrap().video_id, "A");
    }

    #[test]
    fn jump_to_history_restores_intervening_tracks_to_front() {
        let mut q = PlaybackQueue::default();
        q.play_context(
            vec![dummy_track("A"), dummy_track("B"), dummy_track("C"), dummy_track("D")],
            0,
            None,
        );
        q.next_track(false); // cur B, hist [A]
        q.next_track(false); // cur C, hist [A, B]
        assert_eq!(q.history.len(), 2);

        let jumped = q.jump_to_history(0).unwrap().video_id.clone();
        assert_eq!(jumped, "A");
        assert!(q.history.is_empty());
        let upcoming: Vec<&str> = q.context_queue.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(upcoming, vec!["B", "C", "D"]);
    }

    #[test]
    fn unshuffle_restores_original_order() {
        let mut q = PlaybackQueue::default();
        let list: Vec<Track> = (1..=8).map(|i| dummy_track(&i.to_string())).collect();
        q.play_context(list, 1, None); // current = "2"
        q.set_shuffle(true);
        q.set_shuffle(false);
        let ids: Vec<&str> = q
            .context_queue
            .iter()
            .map(|t| t.video_id.as_str())
            .collect();
        assert_eq!(ids, vec!["3", "4", "5", "6", "7", "8"]);
    }

    #[test]
    fn repeat_one_and_repeat_all() {
        let mut q = PlaybackQueue::default();
        q.play_context(vec![dummy_track("1"), dummy_track("2")], 0, None);
        q.repeat = RepeatMode::One;
        assert_eq!(q.next_track(false).unwrap().video_id, "1");
        // Manual next skips past repeat-one
        assert_eq!(q.next_track(true).unwrap().video_id, "2");

        q.repeat = RepeatMode::All;
        assert_eq!(q.next_track(false).unwrap().video_id, "1");
    }

    #[test]
    fn append_radio_tracks_excludes_history_and_duplicates() {
        let mut q = PlaybackQueue::default();
        q.play_context(vec![dummy_track("A"), dummy_track("B")], 0, None);
        q.next_track(false); // current = B, history = [A]
        q.add_to_queue(dummy_track("P"));

        q.append_radio_tracks(vec![
            dummy_track("A"), // in history -> skip
            dummy_track("B"), // current -> skip
            dummy_track("P"), // in priority -> skip
            dummy_track("R1"),
            dummy_track("R1"), // duplicate in batch -> skip
            dummy_track("R2"),
        ]);

        let ids: Vec<&str> = q.context_queue.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["R1", "R2"]);
    }

    #[test]
    fn repeat_all_shuffle_matches_peek_next() {
        let mut q = PlaybackQueue::default();
        let list: Vec<Track> = (1..=5).map(|i| dummy_track(&i.to_string())).collect();
        q.play_context(list, 0, None);
        q.repeat = RepeatMode::All;
        q.set_shuffle(true);
        // Drain remaining context so next_track wraps via RepeatMode::All
        while !q.context_queue.is_empty() {
            q.next_track(false);
        }
        let peeked = q.peek_next().unwrap().video_id.clone();
        let actual = q.next_track(false).unwrap().video_id.clone();
        assert_eq!(peeked, actual);
        assert_eq!(actual, "1");
    }

    #[test]
    fn unshuffle_when_current_from_priority_restores_unplayed_context() {
        let mut q = PlaybackQueue::default();
        q.play_context(
            vec![dummy_track("1"), dummy_track("2"), dummy_track("3")],
            0,
            None,
        );
        q.set_shuffle(true);
        q.add_to_queue(dummy_track("PRIORITY"));
        q.next_track(false); // current = PRIORITY, history = [1]
        q.set_shuffle(false);
        let ids: Vec<&str> = q.context_queue.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["2", "3"]);
    }
}
