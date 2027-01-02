// Track rules: one level of subtracks, moving content between tracks, and automatic cleanup.
use super::*;
use std::collections::BTreeSet;

impl Track {
    // One recording or imported file that fills its own pattern, as opposed to a playable sampler.
    pub fn is_audio(&self) -> bool {
        self.sound == Sound::Sample
            && self.instrument.is_none()
            && self.patterns.first().is_some_and(|p| {
                p.len() == 1 && p[0].at == 0. && (p[0].len - self.size).abs() < 0.001
            })
    }
    // Tracks that make sound from notes. These are the rows of the Channel Rack.
    // Only in the Mixer, like a track for reverb or a vocal bus. With something to play it is
    // always in the Playlist.
    pub fn offstage(&self) -> bool {
        self.bus == Some(true) && self.vacant()
    }
    pub fn vacant(&self) -> bool {
        self.clips.is_empty()
            && self.instrument.is_none()
            && self.patterns.iter().all(Vec::is_empty)
    }
    pub fn is_channel(&self) -> bool {
        self.instrument.is_some()
            || !self.is_audio() && self.clips.iter().any(|c| c.source.is_none())
    }
    // A sampler plays the whole sample on every step.
    pub fn sampler(mut sample: Self) -> Self {
        sample.size = 16.;
        sample.patterns = vec![vec![]];
        sample.clips = vec![Clip::new(0., 16., 0)];
        sample
    }
    // Length of a new note. Samples ring out, everything else lasts one step.
    pub fn step_len(&self, bpm: f32) -> f32 {
        if self.sound == Sound::Sample && self.instrument.is_none() && !self.audio.is_empty() {
            let span = (self.end - self.start).max(0.);
            (self.audio.len() as f32 * span / self.hz as f32 * bpm / 15.).max(0.25)
        } else {
            1.
        }
    }
    // An empty track with the same voice, for content dragged below the last one.
    pub fn lane_like(&self, number: usize) -> Self {
        let mut lane = Track::new(
            if self.sound == Sound::Sample {
                Sound::Keys
            } else {
                self.sound
            },
            self.color,
        );
        lane.name = format!("Track {number}");
        lane.level = 1.;
        lane.clips.clear();
        lane.patch = self.patch;
        lane.size = self.size;
        lane.instrument = self.instrument.as_ref().and_then(|slot| {
            let mut slot = slot.clone();
            slot.scope = slot.native()?.insert().scope;
            slot.curves.clear();
            Some(slot)
        });
        lane
    }
    pub fn rec_lane(&self) -> Option<(String, f32, f32, Vec<[f32; 2]>)> {
        self.rec.then(|| (crate::project::REC.into(), 0., 1., vec![[0., 1.]]))
    }
    fn bare(&self) -> bool {
        !self.rec
            && self.clips.is_empty()
            && self.instrument.is_none()
            && self.auto.is_empty()
            && self.native.lanes.iter().all(|l| l.3.is_empty())
            && self.inserts.iter().all(|s| s.path.as_os_str().is_empty())
    }
}
impl Project {
    // The main track that owns this one.
    // The bar where the last clip that can be heard ends. The Playlist itself may go on for longer.
    pub fn played_bars(&self) -> usize {
        let clips = self.tracks.iter().filter(|t| !t.mute).flat_map(|t| &t.clips);
        let end = clips.filter(|c| !c.muted).map(|c| c.at + c.len).fold(0., f32::max);
        match ((end / 16. - 0.001).ceil() as usize).min(self.bars) {
            0 => self.bars,
            n => n,
        }
    }
    pub fn root(&self, mut i: usize) -> usize {
        while let Some(j) = self.tracks.get(i).and_then(|t| t.routing.parent) {
            i = j;
        }
        i
    }
    pub fn has_children(&self, i: usize) -> bool {
        self.tracks.iter().any(|t| t.routing.parent == Some(i))
    }
    // A track that only receives sound belongs to the Mixer, unless the user chose its place.
    pub fn make_bus(&mut self, i: usize) -> bool {
        let folder = self.has_children(i);
        let Some(t) = self.tracks.get_mut(i) else {
            return false;
        };
        let new = t.bus.is_none() && t.vacant() && !folder && !t.rec;
        if new {
            t.bus = Some(true);
        }
        new
    }
    // Tracks of the Playlist in display order with their depth. Children of folded tracks are
    // left out, and so are tracks that only the Mixer shows.
    pub fn rows(&self, folded: &BTreeSet<usize>) -> Vec<(usize, usize)> {
        let n = self.tracks.len();
        let mut children = vec![vec![]; n + 1];
        for (i, t) in self.tracks.iter().enumerate() {
            children[t.routing.parent.unwrap_or(n)].push(i);
        }
        let mut stack: Vec<_> = children[n].iter().rev().map(|&i| (i, 0)).collect();
        let mut rows = Vec::with_capacity(n);
        while let Some((i, depth)) = stack.pop() {
            let off = self.tracks[i].offstage();
            if !off {
                rows.push((i, depth));
            }
            if off || !folded.contains(&i) {
                let depth = depth + usize::from(!off);
                stack.extend(children[i].iter().rev().map(|&k| (k, depth)));
            }
        }
        rows
    }
    // For the menu of a track: whether the Playlist shows it. None when it has to.
    pub fn stage(&self, i: usize) -> Option<bool> {
        self.tracks.get(i).filter(|t| t.vacant()).map(|t| !t.offstage())
    }
    fn idle(&self, i: usize) -> bool {
        self.tracks[i].bare()
            && !self
                .tracks
                .iter()
                .any(|t| t.routing.edges().any(|(j, _, _)| j == i))
    }
}
impl Studio {
    // Remove one track and keep every stored index pointing at the same thing.
    pub fn drop_track(&mut self, gone: usize) {
        if gone >= self.p.tracks.len() {
            return;
        }
        let map = |i: usize| {
            if i == usize::MAX {
                Some(i)
            } else if i == gone {
                None
            } else {
                Some(i - usize::from(i > gone))
            }
        };
        self.p.tracks.remove(gone);
        self.remap_tracks(map);
        if self.p.tracks.is_empty() {
            self.select(0);
        }
    }
    // Only the track that Rustle itself made for a recording goes away again when nothing was
    // recorded. Every other track stays until somebody deletes it, also without any clips.
    pub fn tidy_tracks(&mut self) -> bool {
        if self.recording() {
            return false;
        }
        let mut changed = false;
        loop {
            for i in 0..self.p.tracks.len() {
                if !self.p.tracks[i].clips.is_empty() || self.p.has_children(i) {
                    self.p.tracks[i].used = false;
                }
            }
            let Some(i) =
                (0..self.p.tracks.len()).rfind(|&i| self.p.tracks[i].used && self.p.idle(i))
            else {
                return changed;
            };
            self.drop_track(i);
            changed = true;
        }
    }
    // The menu command also removes tracks that were created and never used.
    pub fn remove_empty_tracks(&mut self) {
        // A friend may record into a main track that is empty here, and only they know it.
        let friends = self.co.live();
        for t in &mut self.p.tracks {
            t.used = !friends || t.routing.parent.is_some();
        }
        let before = self.p.tracks.len();
        if self.tidy_tracks() {
            self.changed = true;
        }
        self.status = match before - self.p.tracks.len() {
            0 => "No empty tracks".into(),
            1 => "1 empty track removed".into(),
            n => format!("{n} empty tracks removed"),
        };
    }
    // The red button of a track in the Playlist.
    pub fn arm_track(&mut self, i: usize) {
        if self.recording() || i >= self.p.tracks.len() {
            return;
        }
        if self.p.tracks[i].id <= crate::co::doc::BUS {
            crate::co::name(&mut self.p);
        }
        let t = &mut self.p.tracks[i];
        t.rec = !t.rec;
        let (id, on) = (t.id, t.rec);
        if on {
            self.rec_home = id;
            // Friends do not see the button. An empty track must not go to their Mixer.
            t.bus.get_or_insert(false);
        }
        self.prefs.armed.retain(|a| *a != id);
        if on {
            self.prefs.armed.push(id);
            let many = self.prefs.armed.len().saturating_sub(200);
            self.prefs.armed.drain(..many);
        }
        if !cfg!(test) {
            self.persist();
        }
        let t = &self.p.tracks[i];
        self.status = if t.rec { "Recordings now go inside this track, and it always stays" } else { "No longer a recording channel" }.into();
        self.changed = true;
    }
    // The recording channel the next take goes into: the selected one, else the one this person
    // used last, else the first. As long as there is one, no take ends up outside.
    pub fn rec_channel(&self) -> Option<usize> {
        let fits = |i: &usize| self.p.tracks.get(*i).is_some_and(|t| t.rec && t.routing.parent.is_none());
        Some(self.p.root(self.sel))
            .filter(fits)
            .or_else(|| self.p.tracks.iter().position(|t| t.id == self.rec_home).filter(fits))
            .or_else(|| (0..self.p.tracks.len()).find(fits))
    }
    pub fn add_child(&mut self, i: usize) {
        let parent = self.p.root(i);
        let mut t = Track::new(Sound::Keys, self.p.tracks[parent].color);
        t.clips.clear();
        t.level = 1.;
        let count = self
            .p
            .tracks
            .iter()
            .filter(|t| t.routing.parent == Some(parent))
            .count();
        t.name = format!("Subtrack {}", count + 1);
        t.routing.parent = Some(parent);
        self.nav.folded.remove(&parent);
        self.push(t);
    }
    // Shift + Up or Down in the Playlist.
    pub fn shift_clips(&mut self, down: bool) {
        if self.recording() {
            return;
        }
        let mut ids: Vec<(usize, usize)> = self.nav.selected.iter().copied().collect();
        if ids.is_empty() {
            ids.extend(self.clip.map(|j| (self.sel, j)));
        }
        ids.retain(|&(i, j)| self.p.tracks.get(i).is_some_and(|t| j < t.clips.len()));
        if ids.is_empty() {
            return;
        }
        let mut rows: Vec<usize> = self.p.rows(&self.nav.folded).iter().map(|r| r.0).collect();
        let place = |rows: &[usize], i: usize| rows.iter().position(|&k| k == i);
        if ids.iter().any(|&(i, _)| place(&rows, i).is_none()) {
            return;
        }
        let edge = if down { rows.len() - 1 } else { 0 };
        let last = rows[edge];
        let blocked = ids.iter().filter(|x| x.0 == last).count();
        if blocked > 0 {
            if !down || blocked == self.p.tracks[last].clips.len() {
                self.status = if down {
                    "Already on the last track".into()
                } else {
                    "Already on the first track".into()
                };
                return;
            }
            let n = self.p.tracks.len();
            let lane = self.p.tracks[last].lane_like(n + 1);
            self.p.tracks.push(lane);
            rows.push(n);
        }
        // Empty the destination side first: later moves then only append to it.
        ids.sort_by_key(|&(i, j)| {
            let r = place(&rows, i).unwrap();
            (if down { rows.len() - r } else { r }, usize::MAX - j)
        });
        let mut moved = vec![];
        for (i, j) in ids {
            let r = place(&rows, i).unwrap();
            let to = rows[if down { r + 1 } else { r - 1 }];
            let pat = self.p.tracks[i].clips[j].pat;
            if let Some(k) = self.p.move_clip(i, j, to) {
                self.p.tracks[i].release_pattern(pat);
                moved.push((to, k));
            }
        }
        moved.sort();
        let Some(&(to, k)) = moved.first() else {
            return;
        };
        self.select(to);
        if moved.len() == 1 {
            self.clip = Some(k);
            self.pat = self.p.tracks[to].clips[k].pat;
        } else {
            self.nav.selected = moved.into_iter().collect();
        }
        self.changed = true;
    }
    // Shift + Up or Down in the Piano Roll. Pitch and timing stay the same.
    pub fn shift_notes(&mut self, down: bool) {
        let src = self.sel;
        let pat = self.pat;
        let ids: Vec<usize> = self.nav.note_ids.iter().copied().collect();
        if ids.is_empty() || self.recording() {
            return;
        }
        let rows: Vec<usize> = self.p.rows(&self.nav.folded).iter().map(|r| r.0).collect();
        let Some(r) = rows.iter().position(|&i| i == src) else {
            return;
        };
        let fits = |i: &usize| {
            let t = &self.p.tracks[*i];
            t.sound != Sound::Sample || t.is_channel()
        };
        let target = if down {
            rows[r + 1..].iter().copied().find(fits)
        } else {
            rows[..r].iter().rev().copied().find(fits)
        };
        let all = ids.len() == self.p.tracks[src].patterns[pat].len();
        let dst = match target {
            Some(i) => i,
            None if down && !all => {
                let n = self.p.tracks.len();
                let mut lane = self.p.tracks[src].lane_like(n + 1);
                lane.name = format!("{} {}", self.p.tracks[src].name, n + 1);
                self.p.tracks.push(lane);
                n
            }
            None => {
                self.status = "No instrument track in that direction".into();
                return;
            }
        };
        let t = &mut self.p.tracks[src];
        let mut notes: Vec<Note> = ids.iter().rev().map(|&j| t.patterns[pat].remove(j)).collect();
        notes.reverse();
        let size = t.size;
        let mut places: Vec<Clip> = t
            .clips
            .iter()
            .filter(|c| c.pat == pat && c.source.is_none())
            .cloned()
            .collect();
        if all {
            // Nothing is left to play, so the empty clips go too.
            t.clips.retain(|c| c.pat != pat || c.source.is_some());
        }
        if places.is_empty() {
            places.push(Clip::new(0., size, pat));
        }
        let d = &mut self.p.tracks[dst];
        let same = |a: &Clip, b: &Clip| {
            a.source.is_none()
                && (a.at - b.at).abs() < 0.001
                && (a.offset - b.offset).abs() < 0.001
                && (a.len - b.len).abs() < 0.001
        };
        let found: Vec<Option<usize>> = places
            .iter()
            .map(|c| d.clips.iter().find(|x| same(x, c)).map(|x| x.pat))
            .collect();
        let shared = found[0].filter(|p| {
            found.iter().all(|x| x == &Some(*p))
                && d.clips.iter().filter(|c| c.pat == *p).count() == places.len()
        });
        let to = shared.unwrap_or_else(|| {
            // Reuse the first pattern of a track that has never been written to.
            let blank = d.clips.is_empty() && d.patterns.len() == 1 && d.patterns[0].is_empty();
            if !blank {
                d.patterns.push(vec![]);
            }
            let p = d.patterns.len() - 1;
            for c in &places {
                d.clips.push(Clip { pat: p, ..c.clone() });
            }
            p
        });
        d.size = d.size.max(size);
        let first = d.patterns[to].len();
        let count = notes.len();
        d.patterns[to].extend(notes);
        self.select(dst);
        self.pat = to;
        self.clip = self.p.tracks[dst].clips.iter().position(|c| c.pat == to);
        self.nav.note_ids = (first..first + count).collect();
        self.note = Some(first);
        self.nav.piano = true;
        self.changed = true;
        self.status = format!("Notes moved to {}", crate::lang::own(&self.p.tracks[dst].name));
    }
}
impl Track {
    // Moving a clip away takes its pattern along, unless another clip still plays it.
    fn release_pattern(&mut self, pat: usize) {
        if self.patterns.len() > 1
            && pat + 1 == self.patterns.len()
            && !self.clips.iter().any(|c| c.pat == pat)
        {
            self.patterns.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn studio(tracks: Vec<Track>) -> Studio {
        let mut s = Studio::new(None);
        s.a = None;
        s.p.tracks = tracks;
        s
    }
    fn voice(name: &str, key: u8) -> Track {
        let mut t = Track::new(Sound::Keys, 0);
        t.name = name.into();
        t.patterns[0].push(Note::new(0., key));
        t
    }
    #[test]
    fn clips_move_between_tracks_and_back() {
        let mut s = studio(vec![voice("A", 60), voice("B", 62)]);
        s.p.tracks[0].clips.push(Clip::new(16., 16., 0));
        s.nav.selected = [(0, 0), (1, 0)].into();
        // The lower one would leave its track empty: nothing below it to use.
        s.shift_clips(true);
        assert_eq!(s.p.tracks.len(), 2);
        s.p.tracks[1].clips.push(Clip::new(32., 16., 0));
        s.nav.selected = [(0, 0), (1, 0)].into();
        s.shift_clips(true);
        assert_eq!(
            s.p.tracks.iter().map(|t| t.clips.len()).collect::<Vec<_>>(),
            [1, 2, 1]
        );
        let c = &s.p.tracks[2].clips[0];
        assert_eq!(s.p.tracks[2].patterns[c.pat][0].key, 62);
        assert_eq!(s.nav.selected.len(), 2);
        s.shift_clips(false);
        s.remove_empty_tracks();
        assert_eq!(s.p.tracks.len(), 2);
        let c = s.p.tracks[1].clips.last().unwrap();
        assert_eq!(s.p.tracks[1].patterns[c.pat][0].key, 62);
        assert_eq!(s.p.tracks[0].clips.len(), 2);
        s.p.validate().unwrap();
    }
    #[test]
    fn notes_keep_pitch_when_they_change_track() {
        let mut s = studio(vec![voice("A", 60), voice("B", 72)]);
        s.p.tracks[0].patterns[0].push(Note::new(4., 67));
        s.tab = 1;
        s.nav.piano = true;
        s.nav.note_ids = [1].into();
        s.shift_notes(true);
        assert_eq!(s.sel, 1);
        assert_eq!(s.p.tracks[0].patterns[0].len(), 1);
        // Both clips cover the same bar, so the notes join it.
        assert_eq!(s.p.tracks[1].clips.len(), 1);
        let n = s.p.tracks[1].patterns[0][1];
        assert_eq!((n.at, n.key), (4., 67));
        s.shift_notes(false);
        assert_eq!(s.sel, 0);
        assert_eq!(s.p.tracks[0].patterns[0][1].key, 67);
        assert_eq!(s.p.tracks[1].patterns[0].len(), 1);
        s.p.validate().unwrap();
    }
    #[test]
    fn no_track_disappears_by_itself() {
        let mut s = studio(vec![voice("A", 60), voice("B", 60), voice("C", 60)]);
        s.empty_track();
        assert!(!s.tidy_tracks());
        // It had a clip and lost it, and a sound comes in next to it.
        s.p.tracks[1].clips.clear();
        s.p.tracks[2].routing.sends.push((0, 0.5, false));
        assert!(!s.tidy_tracks());
        s.put_audio(Track::sample("Beat".into(), vec![[0.1; 2]; 9000], 48000, 120., 0.), None);
        assert!(!s.tidy_tracks());
        assert_eq!(s.p.tracks.len(), 5);
        // A recording in which nothing was recorded leaves nothing behind.
        s.new_take();
        assert_eq!(s.p.tracks.len(), 6);
        assert!(s.tidy_tracks());
        assert_eq!(s.p.tracks.iter().map(|t| &t.name[..]).filter(|n| ["A", "B", "C", "Beat"].contains(n)).count(), 4);
        s.p.tracks.truncate(3);
        s.p.tracks.remove(1);
        // A send target keeps its track, and a synth keeps its settings.
        s.p.tracks[0].clips.clear();
        assert!(!s.tidy_tracks());
        s.p.tracks[1].routing.sends.clear();
        s.p.tracks[0].instrument = Some(crate::native::Kind::Flux.insert());
        assert!(!s.tidy_tracks());
        s.p.tracks.push(voice("D", 60));
        s.p.tracks[2].clips.clear();
        // Only when somebody asks for it.
        s.remove_empty_tracks();
        assert_eq!(s.p.tracks.len(), 2);
    }
    #[test]
    fn a_recording_channel_stays_and_holds_the_takes() {
        let mut s = studio(vec![voice("Beat", 60), voice("Rik", 60), voice("Kin", 60)]);
        s.p.tracks[1].clips.clear();
        s.p.tracks[2].clips.clear();
        s.arm_track(1);
        s.sel = 0;
        s.new_take();
        assert_eq!(s.p.tracks[3].routing.parent, Some(1));
        // Nothing was recorded: the take goes, the channel stays.
        assert!(s.tidy_tracks());
        assert_eq!(s.p.tracks.len(), 3);
        // With two of them it is the one I used last, unless I select the other.
        s.p.tracks[2].rec = true;
        assert_eq!(s.rec_channel(), Some(1));
        s.sel = 2;
        assert_eq!(s.rec_channel(), Some(2));
        (s.sel, s.rec_home) = (0, 0);
        assert_eq!(s.rec_channel(), Some(1), "a song that was just opened");
        s.remove_empty_tracks();
        assert_eq!(s.p.tracks.len(), 3);
        s.sel = 1;
        s.delete_track();
        assert_eq!(s.p.tracks.len(), 3, "the Delete key does not take it");
        // It is saved with the song.
        let file = std::env::temp_dir().join(format!("rustle-rec-{}.rustle", std::process::id()));
        s.p.save(&file).unwrap();
        let q = Project::load(&file).unwrap();
        let _ = std::fs::remove_file(&file);
        assert!(q.tracks[1].rec && !q.tracks[0].rec && q.tracks[1].native.lanes.is_empty());
        s.arm_track(1);
        s.delete_track();
        assert_eq!(s.p.tracks.len(), 2);
    }
    #[test]
    fn subtracks_have_one_level() {
        let mut s = studio(vec![voice("A", 60), voice("B", 60), voice("C", 60)]);
        s.add_child(0);
        s.add_child(3);
        assert_eq!(s.p.tracks[4].routing.parent, Some(0));
        s.sel = 4;
        s.prefs.nested = true;
        s.new_take();
        assert_eq!(s.p.tracks[5].routing.parent, Some(0));
        assert!(!s.p.route(1, 3, 1), "a subtrack holds no subtrack");
        assert!(!s.p.route(0, 1, 1), "a track with subtracks stays on top");
        assert!(s.p.route(2, 1, 1));
        assert_eq!(
            s.p.rows(&[0].into()).iter().map(|r| r.0).collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }
    #[test]
    fn sampler_steps_ring_out() {
        let mut t = Track::sample("Hit".into(), vec![[0.5; 2]; 24000], 48000, 120., 0.);
        assert!(t.is_audio() && !t.is_channel());
        t = Track::sampler(t);
        assert!(!t.is_audio() && t.is_channel());
        assert_eq!(t.step_len(120.), 4.);
    }
}
