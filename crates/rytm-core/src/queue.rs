use crate::models::{RepeatMode, SessionState, Track};
use rand::seq::SliceRandom;
use std::collections::{HashSet, VecDeque};

const HISTORY_CAP: usize = 500;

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
    /// Index of the current track inside `original_context`, when active.
    current_context_index: Option<usize>,
    /// Video IDs appended by autoplay radio so un-shuffling preserves queued radio tracks.
    radio_ids: HashSet<String>,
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
            current_context_index: None,
            radio_ids: HashSet::new(),
            shuffle: false,
            repeat: RepeatMode::Off,
            autoplay_radio: true,
        }
    }
}

impl PlaybackQueue {
    pub fn original_context(&self) -> &[Track] {
        &self.original_context
    }

    pub fn restore_from_session(&mut self, session: &SessionState) {
        self.current = session.current.clone();
        self.priority_queue = session.priority_queue.iter().cloned().collect();
        self.context_queue = session.context_queue.iter().cloned().collect();
        self.original_context = session.original_context.clone();
        self.context_label = session.context_label.clone();
        self.shuffle = session.shuffle;
        self.repeat = session.repeat;
        self.radio_ids.clear();
        self.current_context_index = self
            .current
            .as_ref()
            .and_then(|cur| self.original_context.iter().position(|t| t.video_id == cur.video_id));
    }

    /// Start playing a single track, replacing context queue (keeps explicit priority queue intact like Spotify).
    pub fn play_track(&mut self, track: Track, context_label: Option<String>) {
        if let Some(prev) = self.current.take() {
            self.push_history(prev);
        }
        self.current = Some(track);
        self.context_queue.clear();
        self.original_context.clear();
        self.current_context_index = None;
        self.radio_ids.clear();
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

        self.radio_ids.clear();
        self.original_context = tracks;
        self.context_label = label;
        self.current = Some(self.original_context[idx].clone());
        self.current_context_index = Some(idx);

        let remaining = if self.shuffle {
            // In shuffle mode, include tracks before idx as well so the whole playlist shuffles
            let mut all_others: Vec<Track> = self
                .original_context
                .iter()
                .enumerate()
                .filter_map(|(i, t)| if i != idx { Some(t.clone()) } else { None })
                .collect();
            let mut rng = rand::rng();
            all_others.shuffle(&mut rng);
            all_others
        } else {
            self.original_context[idx + 1..].to_vec()
        };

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
        let empty = HashSet::new();
        self.append_radio_tracks_filtered(tracks, &empty);
    }

    /// Append autoplay/radio tracks excluding duplicates and any `excluded` video IDs in O(M+N).
    pub fn append_radio_tracks_filtered(&mut self, tracks: Vec<Track>, excluded: &HashSet<String>) {
        let mut seen: HashSet<String> = HashSet::with_capacity(
            1 + self.context_queue.len()
                + self.priority_queue.len()
                + self.history.len()
                + excluded.len(),
        );
        if let Some(cur) = &self.current {
            seen.insert(cur.video_id.clone());
        }
        for t in &self.context_queue {
            seen.insert(t.video_id.clone());
        }
        for t in &self.priority_queue {
            seen.insert(t.video_id.clone());
        }
        for t in &self.history {
            seen.insert(t.video_id.clone());
        }
        for id in excluded {
            seen.insert(id.clone());
        }

        for track in tracks {
            if seen.insert(track.video_id.clone()) {
                self.radio_ids.insert(track.video_id.clone());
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
        if let Some(removed) = self.context_queue.remove(index) {
            if self.radio_ids.contains(&removed.video_id) {
                if !self
                    .context_queue
                    .iter()
                    .any(|t| t.video_id == removed.video_id)
                {
                    self.radio_ids.remove(&removed.video_id);
                }
            } else {
                self.remove_from_original_context(&removed.video_id);
            }
        }
    }

    fn remove_from_original_context(&mut self, video_id: &str) {
        let remove_pos = if let Some(cur_idx) = self.current_context_index {
            self.original_context
                .iter()
                .enumerate()
                .skip(cur_idx + 1)
                .find(|(_, t)| t.video_id == video_id)
                .or_else(|| {
                    self.original_context
                        .iter()
                        .enumerate()
                        .find(|(i, t)| *i != cur_idx && t.video_id == video_id)
                })
                .map(|(i, _)| i)
        } else {
            self.original_context
                .iter()
                .position(|t| t.video_id == video_id)
        };

        if let Some(pos) = remove_pos {
            self.original_context.remove(pos);
            if let Some(cur_idx) = self.current_context_index {
                if pos < cur_idx {
                    self.current_context_index = Some(cur_idx - 1);
                }
            }
        }
    }

    fn find_context_index(&self, video_id: &str, after: Option<usize>) -> Option<usize> {
        if self.radio_ids.contains(video_id) {
            return None;
        }
        if let Some(i) = after {
            if self
                .original_context
                .get(i + 1)
                .is_some_and(|t| t.video_id == video_id)
            {
                return Some(i + 1);
            }
            if let Some((pos, _)) = self
                .original_context
                .iter()
                .enumerate()
                .skip(i + 1)
                .find(|(_, t)| t.video_id == video_id)
            {
                return Some(pos);
            }
        }
        self.original_context
            .iter()
            .position(|t| t.video_id == video_id)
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
        self.current_context_index = self
            .current
            .as_ref()
            .and_then(|t| self.find_context_index(&t.video_id, None));
        self.current.as_ref()
    }

    /// Jump directly to an item in the priority queue without polluting history with skipped items.
    pub fn jump_to_priority(&mut self, index: usize) -> Option<&Track> {
        if index >= self.priority_queue.len() {
            return None;
        }
        if let Some(prev) = self.current.take() {
            self.push_history(prev);
        }
        self.priority_queue.drain(..index);
        self.current = self.priority_queue.pop_front();
        self.current_context_index = None;
        self.current.as_ref()
    }

    /// Jump directly to an item in the context queue without polluting history with skipped items.
    pub fn jump_to_context(&mut self, index: usize) -> Option<&Track> {
        if index >= self.context_queue.len() {
            return None;
        }
        if let Some(prev) = self.current.take() {
            self.push_history(prev);
        }
        self.context_queue.drain(..index);
        let next = self.context_queue.pop_front();
        if let Some(ref track) = next {
            self.current_context_index = if !self.shuffle {
                self.current_context_index
                    .map(|i| i + 1 + index)
                    .filter(|&cand| {
                        self.original_context
                            .get(cand)
                            .is_some_and(|t| t.video_id == track.video_id)
                    })
                    .or_else(|| self.find_context_index(&track.video_id, self.current_context_index))
            } else {
                self.find_context_index(&track.video_id, self.current_context_index)
            };
        }
        self.current = next;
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
            self.current_context_index = None;
            return self.current.as_ref();
        }

        if let Some(next) = self.context_queue.pop_front() {
            if let Some(prev) = self.current.take() {
                self.push_history(prev);
            }
            self.current_context_index = self.find_context_index(&next.video_id, self.current_context_index);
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
                self.radio_ids.clear();
                self.current = Some(first);
                self.current_context_index = Some(0);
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
            self.current_context_index = self.find_context_index(&prev.video_id, None);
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
            // Preserve any radio tracks currently sitting in the context queue.
            let radio_tail: Vec<Track> = self
                .context_queue
                .iter()
                .filter(|t| self.radio_ids.contains(&t.video_id))
                .cloned()
                .collect();

            let mut rest = if let Some(pos) = self
                .current_context_index
                .filter(|&i| i < self.original_context.len())
            {
                self.original_context[pos + 1..].to_vec()
            } else {
                // Current track came from priority/radio queue: keep remaining original context
                // items not already played, current, or queued in priority.
                let mut skip: HashSet<&str> = self
                    .history
                    .iter()
                    .chain(self.priority_queue.iter())
                    .map(|t| t.video_id.as_str())
                    .collect();
                if let Some(cur) = &self.current {
                    skip.insert(cur.video_id.as_str());
                }
                self.original_context
                    .iter()
                    .filter(|t| !skip.contains(t.video_id.as_str()))
                    .cloned()
                    .collect()
            };
            rest.extend(radio_tail);
            self.context_queue = VecDeque::from(rest);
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
        if self.history.len() > HISTORY_CAP {
            let overflow = self.history.len() - HISTORY_CAP;
            self.history.drain(..overflow);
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

    #[test]
    fn jump_to_context_and_priority_do_not_pollute_history() {
        let mut q = PlaybackQueue::default();
        q.play_context(
            vec![
                dummy_track("1"),
                dummy_track("2"),
                dummy_track("3"),
                dummy_track("4"),
            ],
            0,
            None,
        );
        q.jump_to_context(2); // jump from 1 directly to 4 (skipping 2, 3)
        assert_eq!(q.current.as_ref().unwrap().video_id, "4");
        let hist: Vec<&str> = q.history.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(hist, vec!["1"]);

        q.add_to_queue(dummy_track("P1"));
        q.add_to_queue(dummy_track("P2"));
        q.add_to_queue(dummy_track("P3"));
        q.jump_to_priority(2); // jump from 4 directly to P3 (skipping P1, P2)
        assert_eq!(q.current.as_ref().unwrap().video_id, "P3");
        let hist: Vec<&str> = q.history.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(hist, vec!["1", "4"]);
    }

    #[test]
    fn unshuffle_handles_duplicates_removals_and_radio_tracks() {
        let mut q = PlaybackQueue::default();
        // Duplicate "A" at index 0 and index 2; start playing second "A"
        q.play_context(
            vec![
                dummy_track("A"),
                dummy_track("B"),
                dummy_track("A"),
                dummy_track("C"),
                dummy_track("D"),
            ],
            2,
            None,
        );
        q.remove_context(0); // removes "C" from context_queue and original_context
        q.append_radio_tracks(vec![dummy_track("R1")]);
        q.set_shuffle(true);
        q.set_shuffle(false);
        let ids: Vec<&str> = q.context_queue.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["D", "R1"]);

        let mut excluded = HashSet::new();
        excluded.insert("R2".to_string());
        q.append_radio_tracks_filtered(vec![dummy_track("R2"), dummy_track("R3")], &excluded);
        let ids: Vec<&str> = q.context_queue.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, vec!["D", "R1", "R3"]);
    }

    #[test]
    fn history_cap_allows_over_100_items_up_to_500() {
        let mut q = PlaybackQueue::default();
        let tracks: Vec<Track> = (0..520).map(|i| dummy_track(&format!("t{i}"))).collect();
        q.play_context(tracks, 0, None);
        for _ in 0..515 {
            q.next_track(false);
        }
        assert_eq!(q.history.len(), 500);
        assert_eq!(q.history.first().unwrap().video_id, "t15");
    }
}
