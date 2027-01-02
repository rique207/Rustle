use crate::driver::{Output, Plan, Recording};
use crate::host::N;
use crate::{dsp::*, native::Unit, project::*};
use cpal::traits::*;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
    Arc,
};
struct Event {
    at: f64,
    end: f64,
    until: f64,
    n: Note,
    c: usize,
    grain: std::cell::Cell<Grain>,
    singer: std::cell::Cell<crate::sung::Singer>,
}
struct Lane {
    notes: Vec<(u64, u8, u8)>,
    next: Option<u64>,
    input_delay: Vec<Frame>,
    input_at: usize,
    duck: f32,
    delay: Vec<Frame>,
    delay_at: usize,
    enabled: bool,
    // Not heard, but another track is ducked by it.
    ghost: bool,
    // Delay that lines the sound up with each track it is sent to.
    align: Vec<usize>,
    events: Vec<Event>,
    fx: Fx,
    units: Vec<Option<Unit>>,
    synth: Option<Unit>,
    // What the track played in this block, before it is mixed. Tracks are played on
    // several threads, so each has its own buffers.
    block: [Frame; N],
    buf: vst3_host::AudioBuffers,
    peak: Arc<AtomicU32>,
    // Share of the time that this track needed lately.
    cost: Arc<AtomicU32>,
}
// The last block in parts, for measuring a mix. It is only filled on request.
struct Tap {
    tracks: Vec<[Frame; N]>,
    sum: [Frame; N],
}
struct Each<T>(*mut T);
unsafe impl<T: Send> Sync for Each<T> {}
impl<T> Each<T> {
    #[allow(clippy::mut_from_ref)]
    unsafe fn at(&self, i: usize) -> &mut T {
        &mut *self.0.add(i)
    }
}
// What one track plays in this block, with its effects, before it goes into the mix.
// It only touches its own track, so that several can run side by side.
fn play(l: &mut Lane, t: &mut Track, input: &[Frame; N], keys: &[f32; N], frame: u64, step: f64, sr: f64) -> bool {
    l.fx.automate(t, (frame as f64 / step) as f32);
    if !l.enabled && !l.ghost {
        return false;
    }
    let mut block = [[0.; 2]; N];
    let first_event = l.events.partition_point(|e| e.until <= frame as f64);
    let last_event = l
        .events
        .partition_point(|e| e.at < (frame + N as u64) as f64);
    let events = &l.events[first_event.min(last_event)..last_event];
    let clean = t.width == 1.
        && !t.flip
        && t.pan == 0.
        && t.auto.is_empty()
        && (t.bypass
            || (t.comp == 0.
                && t.drive == 0.
                && t.limit >= 1.
                && t.eq == [0.; 3]
                && t.cutoff >= 19999.
                && t.deess == 0.
                && t.tune == 0.
                && t.gate == 0.
                && t.echo == 0.
                && t.room == 0.
                && t.native.pulse == 0.
                && t.native.bands.iter().all(|b| b[1] == 0.)
                && t.native.lanes.is_empty()));
    // An effect that takes the sidechain replaces the simple volume duck.
    let taken = !t.bypass
        && l.units
            .iter()
            .zip(&t.inserts)
            .any(|(u, s)| s.enabled && u.as_ref().is_some_and(|u| u.listens()));
    let ducking =
        l.duck > 0.000001 || !taken && keys.iter().any(|k| *k != 0.);
    if clean
        && events.is_empty()
        && l.delay.is_empty()
        && l.input_delay.is_empty()
        && !ducking
        && t.instrument.is_none()
        && t.inserts.is_empty()
        && input.iter().all(|v| *v == [0.; 2])
    {
        return false;
    }

    if let (Some(inst), Some(synth)) = (&t.instrument, &mut l.synth) {
        if l.next != Some(frame) {
            synth.release();
            for e in events {
                let c = &t.clips[e.c];
                if e.at < frame as f64
                    && e.end > frame as f64
                    && !c.muted
                    && c.source.is_none()
                    && frame as f64 >= c.at as f64 * step
                {
                    synth.note(e.n.key, e.n.vel * c.gain);
                }
            }
        }
        l.next = Some(frame + N as u64);
        let first = l.notes.partition_point(|n| n.0 < frame);
        for &(at, key, velocity) in &l.notes[first..] {
            if at >= frame + N as u64 {
                break;
            }
            synth.note_at((at - frame) as usize, key, velocity as f32 / 127.);
        }
        synth.process(inst, &mut block, (frame as f64 / step) as f32);
    } else if let Some(inst) = &t.instrument {
        if let Some(mut plug) = inst.live.as_ref().and_then(|p| p.audio.try_lock().ok()) {
            use vst3_host::midi::{MidiChannel, MidiEvent};
            let channel = MidiChannel::Ch1;
            if l.next != Some(frame) {
                let _ = plug.send_midi_cc(123, 0, channel);
                for e in events
                    .iter()
                    .filter(|e| e.at < frame as f64 && e.end > frame as f64)
                {
                    let c = &t.clips[e.c];
                    if !c.muted
                        && c.source.is_none()
                        && frame as f64 >= c.at as f64 * step
                    {
                        let _ = plug.send_midi_note(
                            e.n.key,
                            (e.n.vel * c.gain * 127.).clamp(1., 127.) as u8,
                            channel,
                        );
                    }
                }
            }
            l.next = Some(frame + N as u64);
            let first = l.notes.partition_point(|n| n.0 < frame);
            for &(at, note, velocity) in &l.notes[first..] {
                if at >= frame + N as u64 {
                    break;
                }
                let msg = if velocity == 0 {
                    MidiEvent::NoteOff {
                        channel,
                        note,
                        velocity,
                    }
                } else {
                    MidiEvent::NoteOn {
                        channel,
                        note,
                        velocity,
                    }
                };
                if plug.send_midi_event_at(msg, (at - frame) as i32).is_err() {
                    inst.errors.fetch_add(1, Relaxed);
                }
            }
            inst.automate(&mut plug, (frame as f64 / step) as f32);
            for ch in &mut l.buf.inputs {
                ch.fill(0.)
            }
            for ch in &mut l.buf.outputs {
                ch.fill(0.)
            }
            if plug.process_audio(&mut l.buf).is_ok() {
                for (j, x) in block.iter_mut().enumerate() {
                    for k in 0..2 {
                        let y = l.buf.outputs[k][j];
                        if y.is_finite() {
                            x[k] = y;
                        }
                    }
                }
            } else {
                inst.errors.fetch_add(1, Relaxed);
            }
        }
    }
    let bends = t.bends();
    for e in events {
        let c = &t.clips[e.c];
        if c.muted || (t.instrument.is_some() && c.source.is_none()) {
            continue;
        }
        let source = c.source.as_deref().unwrap_or(t);
        let pitch = ratio(e.n, t.pitch);
        let duration = ((e.end - e.at) / sr) as f32;
        let steady = c.fade <= 0. && c.out <= 0.;
        let first = (e.at - frame as f64).ceil().max(0.) as usize;
        let mut grain = e.grain.get();
        let mut singer = e.singer.get();
        let voice = (bends && !source.rev).then(|| source.sung()).filter(|v| v.single);
        for (j, v) in block.iter_mut().enumerate().skip(first) {
            let f = (frame + j as u64) as f64;
            if f >= e.end {
                break;
            }
            let pos = (f / step) as f32;
            if pos < c.at {
                continue;
            }
            let gain = if steady { c.gain } else { c.envelope(pos) };
            let time = (f - e.at) / sr;
            let s = tuned(source, pitch, e.n, time, duration, Some(&mut grain), voice.map(|v| (v, &mut singer)));
            v[0] += s[0] * gain;
            v[1] += s[1] * gain;
        }
        e.grain.set(grain);
        e.singer.set(singer);
    }
    for (j, sample) in block.iter_mut().enumerate() {
        let pos = ((frame + j as u64) as f64 / step) as f32;
        let mut v = *sample;
        if !l.input_delay.is_empty() {
            std::mem::swap(&mut v, &mut l.input_delay[l.input_at]);
            l.input_at = (l.input_at + 1) % l.input_delay.len();
        }
        for k in 0..2 {
            v[k] += input[j][k];
        }
        if clean && !ducking {
            *sample = [v[0] * t.level, v[1] * t.level];
            continue;
        }
        let key = if taken { 0. } else { keys[j] };
        l.duck += (key - l.duck)
            * if key > l.duck {
                500. / sr as f32
            } else {
                9. / sr as f32
            };
        let duck = if t.bypass {
            1.
        } else {
            1. / (1. + l.duck * 5.)
        };
        let pulse = if t.native.pulse > 0. && !t.bypass {
            let phase = (pos * 0.5).fract();
            1. - t.native.pulse
                * (1. - (phase * 40.).min(1.) * ((0.72 - phase) * 15.).clamp(0., 1.))
        } else {
            1.
        };
        *sample = l.fx.apply(t, v).map(|x| x * t.gain(pos) * duck * pulse);
    }
    if !t.bypass {
        let pos = (frame as f64 / step) as f32;
        for (insert, unit) in t.inserts.iter().zip(&mut l.units) {
            match unit {
                Some(unit) => {
                    unit.listen(keys);
                    unit.process(insert, &mut block, pos)
                }
                None => insert.process(&mut block, &mut l.buf, pos),
            }
        }
    }
    l.block = block;
    true
}
pub struct Engine {
    pub latency: usize,
    // Nothing is cut off at full level, because a guard comes after it.
    pub free: bool,
    tap: Option<Box<Tap>>,
    bus: Fx,
    bus_units: Vec<Option<Unit>>,
    cache: [Frame; N],
    at: u64,
    buf: vst3_host::AudioBuffers,
    p: Project,
    lanes: Vec<Lane>,
    order: Vec<usize>,
    // Groups of tracks in that order that do not feed each other. The ones with the most
    // work come first in the second list, which is the order they are started in.
    groups: Vec<(std::ops::Range<usize>, Vec<usize>)>,
    pool: &'static crate::pool::Pool,
    sounds: Vec<bool>,
    inputs: Vec<[Frame; N]>,
    keys: Vec<[f32; N]>,
    ghosts: Vec<bool>,
    sr: f64,
    step: f64,
    pub len: u64,
    // Set while the master volume has an automation clip.
    fader: bool,
    // Level of the master strip without that clip.
    strip: f32,
    gain: [f32; 2],
}
impl Engine {
    pub fn new(p: &Project, hz: u32) -> Self {
        let sr = hz as f64;
        let step = sr * 15. / p.bpm as f64;
        let solo = p.tracks.iter().any(|t| t.solo);
        let lag = |t: &Track| {
            // A muted track still plays for the ones that it ducks.
            if t.bypass || t.mute && !t.routing.sends.iter().any(|e| e.2) {
                0
            } else {
                t.inserts
                    .iter()
                    .map(|x| x.lag(hz))
                    .sum::<usize>()
                    .min(hz as usize * 3)
            }
        };
        let units = |t: &Track| {
            t.inserts
                .iter()
                .map(|x| Unit::new(x, hz as f32, p.bpm))
                .collect::<Vec<_>>()
        };
        let mut order = p.order().unwrap_or_default();
        let mut depth = vec![0; order.len()];
        for &i in &order {
            for (j, _, _) in p.tracks[i].routing.edges() {
                depth[j] = depth[j].max(depth[i] + 1);
            }
        }
        order.sort_by_key(|i| depth[*i]);
        let weight = |i: &usize| {
            let t = &p.tracks[*i];
            let each = t.inserts.iter().map(|x| if x.idle() || t.bypass { 0 } else if x.live.is_some() { 3 } else { 1 });
            each.sum::<usize>() + if t.instrument.is_some() { 3 } else { 1 }
        };
        let mut groups: Vec<(std::ops::Range<usize>, Vec<usize>)> = vec![];
        for part in order.chunk_by(|a, b| depth[*a] == depth[*b]) {
            let at = groups.last().map_or(0, |g| g.0.end);
            let mut first = part.to_vec();
            first.sort_by_key(|i| std::cmp::Reverse(weight(i)));
            groups.push((at..at + part.len(), first));
        }
        let mut before = vec![0; order.len()];
        let mut active = vec![!solo; order.len()];
        let mut audible = active.clone();
        for &i in order.iter().rev() {
            let t = &p.tracks[i];
            active[i] |= t.solo || t.routing.parent.is_some_and(|j| active[j]);
        }
        let mut latency = 0;
        for &i in &order {
            let t = &p.tracks[i];
            audible[i] |= active[i];
            let arrival = before[i] + lag(t);
            for (j, _, _) in t.routing.edges() {
                before[j] = before[j].max(arrival);
                audible[j] |= audible[i];
            }
            latency = latency.max(arrival);
        }
        // Tracks that are muted, or left out by a solo, still drive the sidechain of one
        // that is heard, together with everything that feeds them.
        let mut drives = vec![false; order.len()];
        for &i in order.iter().rev() {
            drives[i] = p.tracks[i].routing.edges().any(|(j, _, key)| {
                if key {
                    audible[j] && !p.tracks[j].mute
                } else {
                    drives[j] && !p.tracks[i].mute
                }
            });
        }
        let mut after = vec![0; order.len()];
        for &i in &order {
            let t = &p.tracks[i];
            let dest = t.routing.main().map_or(latency, |j| before[j]);
            after[i] = dest.saturating_sub(before[i] + lag(t)).min(3 * hz as usize);
        }

        let lanes: Vec<Lane> = p
            .tracks
            .iter()
            .enumerate()
            .map(|(idx, t)| {
                let mut events = vec![];
                let enabled = !t.mute && audible[idx];
                let ghost = !enabled && drives[idx];
                if ghost || !t.mute && active[idx] {
                    for (i, c) in t.clips.iter().enumerate() {
                        for n in &t.patterns[c.pat] {
                            let seed = (n.at.to_bits() ^ c.at.to_bits() ^ n.key as u32)
                                .wrapping_mul(2654435761);
                            if (seed >> 8) as f32 / 16777216. >= n.chance {
                                continue;
                            }
                            for j in 0..n.repeat {
                                let l = n.len / n.repeat as f32;
                                let at = c.at + n.at - c.offset
                                    + j as f32 * l
                                    + if n.at as i32 % 2 == 1 {
                                        p.swing + t.swing
                                    } else {
                                        0.
                                    };
                                let end = (at + l).min(c.at + c.len);
                                if end > c.at && at < c.at + c.len {
                                    events.push(Event {
                                        at: at as f64 * step,
                                        end: end as f64 * step,
                                        until: 0.,
                                        n: *n,
                                        c: i,
                                        grain: Default::default(),
                                        singer: Default::default(),
                                    })
                                }
                            }
                        }
                    }
                }
                events.sort_by(|a, b| a.at.total_cmp(&b.at));
                let mut end = 0f64;
                for e in &mut events {
                    end = end.max(e.end);
                    e.until = end
                }
                Lane {
                    input_delay: vec![[0.; 2]; before[idx].min(3 * hz as usize)],
                    input_at: 0,
                    duck: 0.,
                    delay: vec![[0.; 2]; after[idx]],
                    delay_at: 0,
                    enabled,
                    ghost,
                    align: {
                        let ready = before[idx] + lag(t);
                        t.routing
                            .edges()
                            .map(|(j, ..)| before[j].saturating_sub(ready).min(after[idx]))
                            .collect()
                    },
                    notes: if t.instrument.is_some() {
                        let mut notes = Vec::new();
                        for e in &events {
                            let clip = &t.clips[e.c];
                            if clip.source.is_some() || clip.muted {
                                continue;
                            }
                            let start = e.at.max(clip.at as f64 * step) as u64;
                            let end = e.end as u64;
                            if end > start {
                                notes.push((
                                    start,
                                    e.n.key,
                                    (e.n.vel * clip.gain * 127.).round().clamp(1., 127.) as u8,
                                ));
                                notes.push((end, e.n.key, 0));
                            }
                        }
                        notes.sort_by_key(|n| (n.0, n.2));
                        notes
                    } else {
                        vec![]
                    },
                    next: None,
                    events,
                    fx: Fx::new(t, hz as f32, p.bpm),
                    units: units(t),
                    synth: t
                        .instrument
                        .as_ref()
                        .and_then(|x| Unit::new(x, hz as f32, p.bpm)),
                    block: [[0.; 2]; N],
                    buf: vst3_host::AudioBuffers::new(2, 2, N, sr),
                    peak: Arc::default(),
                    cost: Arc::default(),
                }
            })
            .collect();
        // Listened to here, not while it plays.
        for t in p.tracks.iter().filter(|t| t.bends()) {
            let own = t.clips.iter().any(|c| c.source.is_none()) && t.instrument.is_none();
            let sources = t.clips.iter().filter_map(|c| c.source.as_deref());
            for s in sources.chain(own.then_some(t)).filter(|s| s.sound == Sound::Sample) {
                s.sung();
            }
        }
        let mut master = p.bus.clone();
        // Outside its automation clip the master returns to the fader.
        master.level = p.master;
        Self {
            tap: None,
            free: false,
            fader: p
                .bus
                .native
                .lanes
                .iter()
                .any(|l| l.0 == "Volume" && !l.3.is_empty()),
            strip: p.bus.level,
            gain: [p.master; 2],
            bus: Fx::new(&master, hz as f32, p.bpm),
            bus_units: units(&p.bus),
            latency: latency
                + if p.bus.bypass {
                    0
                } else {
                    p.bus
                        .inserts
                        .iter()
                        .map(|x| x.lag(hz))
                        .sum::<usize>()
                        .min(hz as usize * 3)
                },
            cache: [[0.; 2]; N],
            at: u64::MAX,
            buf: vst3_host::AudioBuffers::new(2, 2, N, sr),
            p: p.clone(),
            sounds: vec![false; order.len()],
            inputs: vec![[[0.; 2]; N]; order.len()],
            keys: vec![[0.; N]; order.len()],
            ghosts: lanes.iter().map(|l| l.ghost).collect(),
            order,
            groups,
            pool: crate::pool::background(),
            lanes,
            sr,
            step,
            len: (p.bars as f64 * 16. * step).round() as u64,
        }
    }
    // Playback does not share its threads with exports and measurements.
    pub fn live(mut self) -> Self {
        self.pool = crate::pool::live();
        self
    }
    #[cfg(test)]
    pub fn alone(&mut self) {
        for g in &mut self.groups {
            g.1.clear();
        }
    }
    pub fn listen_in(&mut self) {
        self.tap = Some(Box::new(Tap {
            tracks: vec![[[0.; 2]; N]; self.lanes.len()],
            sum: [[0.; 2]; N],
        }));
    }
    // A track after its own effects, and what its subtracks and sends brought in.
    pub fn heard(&self, i: usize) -> (&[Frame; N], &[Frame; N]) {
        (&self.tap.as_ref().unwrap().tracks[i], &self.inputs[i])
    }
    // All tracks before the master, and the master effects before the last fader.
    pub fn mixed(&self) -> (&[Frame; N], &[Frame; N]) {
        (&self.tap.as_ref().unwrap().sum, &self.cache)
    }
    // Built-in effect and synth state follows an edited graph, playing or not.
    fn carry_units(&mut self, old: &mut Self) {
        let pair = |new: &mut Vec<Option<Unit>>, old: &mut Vec<Option<Unit>>| {
            for (a, b) in new.iter_mut().zip(old) {
                if let (Some(a), Some(b)) = (a, b) {
                    a.carry(b);
                }
            }
        };
        pair(&mut self.bus_units, &mut old.bus_units);
        for (i, (a, b)) in self.lanes.iter_mut().zip(&mut old.lanes).enumerate() {
            if self.p.tracks[i].name != old.p.tracks[i].name {
                continue;
            }
            pair(&mut a.units, &mut b.units);
            if let (Some(x), Some(y)) = (&mut a.synth, &mut b.synth) {
                x.carry(y);
                a.next = b.next;
            }
        }
    }
    // Goes on where the engine before a change stopped. False if that would be heard.
    pub fn take_over(&mut self, old: &mut Self, running: bool, pos: u64) -> bool {
        let smooth = running
            && old.lanes.len() == self.lanes.len()
            && old.step == self.step;
        if old.lanes.len() == self.lanes.len() && old.step == self.step {
            self.carry_units(old);
        }
        if smooth {
            self.bus.carry(&mut old.bus);
            for (i, (a, b)) in self.lanes.iter_mut().zip(&mut old.lanes).enumerate() {
                if self.p.tracks[i].name != old.p.tracks[i].name {
                    continue;
                }
                a.fx.carry(&mut b.fx);
                a.duck = b.duck;
                if a.delay.len() == b.delay.len() {
                    std::mem::swap(&mut a.delay, &mut b.delay);
                    a.delay_at = b.delay_at;
                }
                if a.input_delay.len() == b.input_delay.len() {
                    std::mem::swap(&mut a.input_delay, &mut b.input_delay);
                    a.input_at = b.input_at;
                }
            }
            if pos.wrapping_sub(old.at) < N as u64 && old.at != u64::MAX {
                self.at = old.at;
                self.cache = old.cache;
            }
        }
        smooth
    }
    #[cfg(test)]
    pub fn lane_peak(&self, i: usize) -> f32 {
        f32::from_bits(self.lanes[i].peak.swap(0, Relaxed))
    }
    pub fn frame(&mut self, frame: u64, metro: bool) -> Frame {
        if frame.wrapping_sub(self.at) >= N as u64 || self.at == u64::MAX {
            let _flush = crate::pool::Flush::new();
            self.at = frame;
            self.cache.fill([0.; 2]);
            self.inputs.fill([[0.; 2]; N]);
            self.keys.fill([0.; N]);
            if let Some(tap) = &mut self.tap {
                tap.tracks.fill([[0.; 2]; N]);
            }
            let (step, sr) = (self.step, self.sr);
            for (span, first) in &self.groups {
                // Every index comes up once, so no two threads get the same track.
                let (lanes, tracks) = (Each(self.lanes.as_mut_ptr()), Each(self.p.tracks.as_mut_ptr()));
                let (inputs, keys, sounds) = (&self.inputs, &self.keys, Each(self.sounds.as_mut_ptr()));
                let one = |idx: usize| unsafe {
                    let t = std::time::Instant::now();
                    *sounds.at(idx) = play(lanes.at(idx), tracks.at(idx), &inputs[idx], &keys[idx], frame, step, sr);
                    let now = t.elapsed().as_secs_f32() * sr as f32 / N as f32;
                    let old = f32::from_bits(lanes.at(idx).cost.load(Relaxed));
                    lanes.at(idx).cost.store((old + (now - old) / 64.).to_bits(), Relaxed);
                };
                if first.len() > 1 {
                    self.pool.run(first.len(), &|k| one(first[k]));
                } else {
                    self.order[span.clone()].iter().for_each(|i| one(*i));
                }
                for &idx in &self.order[span.clone()] {
                    if !self.sounds[idx] {
                        continue;
                    }
                    let l = &mut self.lanes[idx];
                    let t = &self.p.tracks[idx];
                    let block = l.block;
                    if let Some(tap) = self.tap.as_mut().filter(|_| !l.ghost) {
                        tap.tracks[idx] = block;
                    }
                    let mut peak = 0f32;
                    for (j, (out, mut v)) in self.cache.iter_mut().zip(block).enumerate() {
                        let (fresh, at) = (v, l.delay_at);
                        if !l.delay.is_empty() {
                            std::mem::swap(&mut v, &mut l.delay[l.delay_at]);
                            l.delay_at = (l.delay_at + 1) % l.delay.len();
                        }
                        if !l.ghost {
                            peak = peak.max(v[0].abs()).max(v[1].abs());
                        }
                        if t.routing.to_master() && !l.ghost {
                            out[0] += v[0];
                            out[1] += v[1];
                        }
                        for ((dst, mix, key), &late) in t.routing.edges().zip(&l.align) {
                            // The other track works ahead of the output, so take the sound
                            // from the point of the delay that matches it.
                            let size = l.delay.len();
                            let v = match late {
                                0 => fresh,
                                n if n >= size => v,
                                n => l.delay[(at + size - n) % size],
                            };
                            if l.ghost && !key && !self.ghosts[dst] {
                                continue;
                            }
                            if key {
                                self.keys[dst][j] += mix * v[0].abs().max(v[1].abs());
                            } else {
                                for k in 0..2 {
                                    self.inputs[dst][j][k] += mix * v[k];
                                }
                            }
                        }
                    }
                    l.peak.fetch_max(peak.to_bits(), Relaxed);
                }
            }
            if let Some(tap) = &mut self.tap {
                tap.sum = self.cache;
            }
            let t = &mut self.p.bus;
            if self.fader {
                // The master fader glides across each block while its automation plays.
                let mut at = |frame: u64| {
                    self.bus.automate(t, (frame as f64 / self.step) as f32);
                    t.level
                };
                self.gain = [at(frame), at(frame + N as u64)];
            }
            self.bus.automate(t, (frame as f64 / self.step) as f32);
            if self.fader {
                // The glide above already carries the clip, so it must not count twice.
                t.level = self.strip;
            }
            for frame in &mut self.cache {
                *frame = self.bus.apply(t, *frame)
            }
            if !t.bypass {
                let pos = (frame as f64 / self.step) as f32;
                for (insert, unit) in t.inserts.iter().zip(&mut self.bus_units) {
                    match unit {
                        Some(unit) => unit.process(insert, &mut self.cache, pos),
                        None => insert.process(&mut self.cache, &mut self.buf, pos),
                    }
                }
            }
        }
        let mut y = self.cache[(frame - self.at) as usize];
        let f = frame as f64;
        let pos = (f / self.step) as f32;
        if metro {
            let x = (f % (self.step * 4.) / self.sr) as f32;
            if x < 0.04 {
                let tick = (x * if pos % 16. < 1. { 9400. } else { 6200. }).sin()
                    * 0.32
                    * (-130. * x).exp();
                y[0] += tick;
                y[1] += tick
            }
        }
        let gain = if self.fader {
            let u = (frame - self.at) as f32 / N as f32;
            self.gain[0] + (self.gain[1] - self.gain[0]) * u
        } else {
            self.p.master
        };
        // The song is heard here the way it is exported. What only plays for a try is kept
        // from crackling at the very end.
        y.map(|v| if self.free { v * gain } else { (v * gain).clamp(-1., 1.) })
    }
}
#[derive(Default)]
pub struct State {
    pub single: AtomicBool,
    pub run: AtomicBool,
    // The song is playing but waits in silence while the playhead is moved by hand.
    pub hold: AtomicBool,

    pub looping: AtomicBool,
    // While recording, the song goes on past its last bar.
    pub endless: AtomicBool,
    pub metro: AtomicBool,
    pub origin: AtomicU64,
    pub range_start: AtomicU64,
    pub range_end: AtomicU64,
    pub pos: AtomicU64,
    pub seek: AtomicU64,
    pub peak: AtomicU32,
    pub errors: AtomicU32,
    pub block_frames: AtomicU32,
    pub render_us: AtomicU32,
    // Share of the time that the sound needed lately, in thousandths, and what it is made of.
    pub busy: AtomicU32,
    spent: [AtomicU32; 2],
    pub overruns: AtomicU32,
    pub xruns: AtomicU32,
    // When the first sample of a take went into the microphone, and when the song left the
    // buffer, in microseconds of 'clock'. Zero is not known yet.
    pub mic_at: AtomicU64,
    pub song_at: AtomicU64,
    pub faulted: AtomicBool,
    pub monitor: AtomicBool,
    pub input: AtomicU32,
    pub count: AtomicU64,
}
impl State {
    fn render_timing(&self, frames: usize, hz: u32, elapsed: std::time::Duration) {
        self.block_frames.store(frames as u32, Relaxed);
        self.render_us
            .store(elapsed.as_micros().min(u32::MAX as u128) as u32, Relaxed);
        // A small buffer gets its sound in blocks: one call does the work and the next ones
        // have none. Only many of them together tell how much there is to do.
        let us = self.spent[0].load(Relaxed).saturating_add(elapsed.as_micros().min(1_000_000) as u32);
        let all = self.spent[1].load(Relaxed) + frames as u32;
        let full = all >= hz / 20;
        if full {
            self.busy.store((us as u64 * hz as u64 / (all as u64 * 1000)) as u32, Relaxed);
        }
        self.spent[0].store(if full { 0 } else { us }, Relaxed);
        self.spent[1].store(if full { 0 } else { all }, Relaxed);
        // A missed rendering budget is distinct from a driver-reported discontinuity.
        if frames != 0 && elapsed.as_nanos() * hz as u128 > frames as u128 * 1_000_000_000 {
            self.overruns.fetch_add(1, Relaxed);
        }
    }

    pub(crate) fn fault(&self) {
        self.run.store(false, Relaxed);
        if !self.faulted.swap(true, Relaxed) {
            self.errors.fetch_add(1, Relaxed);
        }
    }

    // Never re-enter a partially unwound DSP graph. Reopening audio creates fresh state.
    fn guarded(&self, work: impl FnOnce()) -> bool {
        if self.faulted.load(Relaxed) {
            self.run.store(false, Relaxed);
            return false;
        }
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).is_err() {
            self.fault();
            return false;
        }
        true
    }

    fn render_block(
        &self,
        out: &mut [f32],
        ch: usize,
        hz: u32,
        render: &mut impl FnMut(&mut [f32]),
    ) {
        let start = std::time::Instant::now();
        if self.guarded(|| render(out)) {
            self.render_timing(out.len() / ch, hz, start.elapsed());
        } else {
            out.fill(0.);
            self.peak.store(0, Relaxed);
        }
    }
}

const UNKNOWN: u64 = u64::MAX;
fn clock() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    // Far from zero, so that something can lie before the start.
    START.get_or_init(std::time::Instant::now).elapsed().as_micros() as u64 + 60_000_000
}
// Milliseconds of a take that came in before its song began. Below zero the song was first.
pub fn ahead(mic: u64, song: u64) -> Option<f32> {
    let known = |t: u64| t != 0 && t != UNKNOWN;
    let ms = (song as i64).wrapping_sub(mic as i64) as f32 / 1000.;
    (known(mic) && known(song) && (-1000. ..1000.).contains(&ms)).then_some(ms)
}
// The first request fills the whole buffer. Outputs that always ask for all of it say nothing.
fn ran_dry(now: usize, full: &mut usize, before: &mut usize) -> bool {
    let dry = *full > 0 && now >= *full && *before < *full;
    *full = now.max(*full);
    *before = now;
    dry
}

fn finite_sample(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(-1., 1.)
    } else {
        0.
    }
}

pub struct Audio {
    pub reference: Arc<crate::video::Reference>,
    pub notes: Arc<crossbeam_queue::ArrayQueue<(u8, u8, usize)>>,
    pub state: Arc<State>,
    pub hz: u32,
    pub name: String,
    pub meters: Vec<Arc<AtomicU32>>,
    pub costs: Vec<Arc<AtomicU32>>,
    pub audition: Arc<std::sync::Mutex<Option<(Vec<Frame>, usize)>>>,
    send: Producer<Engine>,
    back: Consumer<Engine>,
    _stream: Output,
    pub rec: Option<(Recording, Consumer<Frame>, Vec<Frame>, f32)>,
    monitor: Arc<crossbeam_queue::ArrayQueue<Frame>>,
}
pub fn devices(input: bool) -> Vec<String> {
    let h = cpal::default_host();
    (if input {
        h.input_devices()
    } else {
        h.output_devices()
    })
    .into_iter()
    .flatten()
    .filter_map(|d| d.name().ok())
    .collect()
}
pub fn device(input: bool, name: &str) -> Result<cpal::Device> {
    let h = cpal::default_host();
    if !name.is_empty() {
        return h
            .devices()
            .map_err(err)?
            .find(|d| d.name().ok().as_deref() == Some(name))
            .ok_or("Device missing".into());
    }
    (if input {
        h.default_input_device()
    } else {
        h.default_output_device()
    })
    .ok_or("No audio device".into())
}
impl Audio {
    pub fn open(p: &Project, name: &str, buf: u32) -> Result<Self> {
        Self::configured(p, 0, name, "", buf)
    }
    pub fn configured(
        p: &Project,
        driver: usize,
        name: &str,
        input: &str,
        buf: u32,
    ) -> Result<Self> {
        let mut wasapi = None;
        let mut native = None;
        let (hz, ch, display) = if driver == 0 {
            let d = device(false, name)?;
            let mut cfg = d.default_output_config().map_err(err)?.config();
            if buf > 0 {
                cfg.buffer_size = cpal::BufferSize::Fixed(buf)
            }
            let data = (
                cfg.sample_rate.0,
                cfg.channels as usize,
                d.name().unwrap_or_default(),
            );
            wasapi = Some((d, cfg));
            data
        } else {
            let plan = Plan::new(driver, name, input)?;
            let data = (plan.hz, plan.ch, plan.name.clone());
            native = Some(plan);
            data
        };
        if ch == 0 || hz == 0 || hz > 768_000 {
            return Err("Invalid output channel count or sample rate".into());
        }
        let mut e = Engine::new(p, hz).live();
        e.free = p.title == crate::pitch::ALONE;
        let meters = e.lanes.iter().map(|l| l.peak.clone()).collect();
        let costs = e.lanes.iter().map(|l| l.cost.clone()).collect();
        let (send, mut rx) = RingBuffer::<Engine>::new(2);
        let (mut tx, back) = RingBuffer::new(4);
        let monitor = Arc::new(crossbeam_queue::ArrayQueue::<Frame>::new(8192));
        let mic = monitor.clone();
        let reference = crate::video::Reference::new(hz);
        let video = reference.clone();
        let state = Arc::new(State::default());
        let s = state.clone();
        let er = s.clone();
        let mut pos = 0u64;
        let mut last = [0.; 2];
        let mut ramp = 0f32;
        let mut held = [0.; 2];
        let notes = Arc::new(crossbeam_queue::ArrayQueue::<(u8, u8, usize)>::new(512));
        let incoming = notes.clone();
        let mut voices = crate::keys::Voices::default();
        let audition: Arc<std::sync::Mutex<Option<(Vec<Frame>, usize)>>> = Default::default();
        let preview_slot = audition.clone();
        let mut guard = crate::guard::Guard::new(hz);
        let mut was_running = false;
        let mut idle_track: Option<usize> = None;
        let mut idle_left = 0u32;
        let mut idle_at = N;
        let mut idle = [[0f32; 2]; N];
        let mut render = move |out: &mut [f32]| {
            if tx.slots() > 0 {
                if let Ok(mut new) = rx.pop() {
                    let smooth = new.take_over(&mut e, s.run.load(Relaxed), pos);
                    let _ = tx.push(std::mem::replace(&mut e, new));
                    if !smooth {
                        held = last;
                        ramp = 1.;
                    }
                }
            }
            let hold = s.hold.load(Relaxed);
            let running = s.run.load(Relaxed) && !hold;
            if running && !was_running {
                held = last;
                ramp = 1.;
            }
            if was_running && !running {
                for synth in e.lanes.iter_mut().filter_map(|l| l.synth.as_mut()) {
                    synth.release();
                }
                for t in &e.p.tracks {
                    if let Some(mut plug) = t
                        .instrument
                        .as_ref()
                        .and_then(|i| i.live.as_ref())
                        .and_then(|p| p.audio.try_lock().ok())
                    {
                        let _ = plug.send_midi_cc(123, 0, vst3_host::midi::MidiChannel::Ch1);
                    }
                }
                idle_track = None;
                idle_at = N;
            }
            was_running = running;
            // Defer new arrivals to the next block even during a continuous MIDI flood.
            for _ in 0..incoming.len() {
                let Some(event) = incoming.pop() else { break };
                let (key, velocity, track) = event;
                if key >= crate::keys::CONTROL {
                    if let Some(mut plug) = e
                        .p
                        .tracks
                        .get(track)
                        .and_then(|t| t.instrument.as_ref())
                        .and_then(|i| i.live.as_ref())
                        .and_then(|p| p.audio.try_lock().ok())
                    {
                        let channel = vst3_host::midi::MidiChannel::Ch1;
                        let _ = if key == crate::keys::BEND {
                            plug.send_midi_event(vst3_host::midi::MidiEvent::PitchBend {
                                channel,
                                value: (velocity as u16) << 7,
                            })
                        } else {
                            plug.send_midi_cc(key - crate::keys::CONTROL, velocity, channel)
                        };
                    }
                    continue;
                }
                if let Some(synth) = e.lanes.get_mut(track).and_then(|l| l.synth.as_mut()) {
                    synth.note(key, velocity as f32 / 127.);
                    if !running {
                        idle_track = Some(track);
                        idle_left = if velocity > 0 { hz * 30 } else { hz * 6 };
                        idle_at = N;
                    }
                } else if let Some(inst) = e.p.tracks.get(track).and_then(|t| t.instrument.as_ref()) {
                    if let Some(mut plug) = inst.live.as_ref().and_then(|p| p.audio.try_lock().ok()) {
                        let ch = vst3_host::midi::MidiChannel::Ch1;
                        let result = if velocity > 0 {
                            plug.send_midi_note(key, velocity, ch)
                        } else {
                            plug.send_midi_note_off(key, ch)
                        };
                        if result.is_err() {
                            inst.errors.fetch_add(1, Relaxed);
                        }
                        if !running {
                            idle_track = Some(track);
                            idle_left = if velocity > 0 { hz * 30 } else { hz * 2 };
                            idle_at = N;
                        }
                    }
                } else {
                    voices.event(event);
                }
            }
            let mut preview = audition.try_lock().ok();

            let seek = s.seek.swap(0, Relaxed);
            if seek > 0 {
                pos = seek - 1;
                held = last;
                ramp = 1.
            }
            let mut peak = 0f32;
            let start = s.range_start.load(Relaxed);
            let end = s.range_end.load(Relaxed).min(e.len);
            for o in out.chunks_exact_mut(ch) {
                if s.run.load(Relaxed) && !hold {
                    if end > start && (pos >= end || pos < start) {
                        if pos >= end && s.single.load(Relaxed) {
                            s.run.store(false, Relaxed);
                        }
                        pos = start;
                    } else if pos >= e.len && !s.endless.load(Relaxed) {
                        if s.looping.load(Relaxed) {
                            pos = 0;
                        } else {
                            pos = s.origin.load(Relaxed);
                            s.run.store(false, Relaxed);
                        }
                    }
                }
                let mut v = if s.run.load(Relaxed) && !hold {
                    let mut v = e.frame(pos, s.metro.load(Relaxed));
                    video.mix(pos, &mut v);
                    pos += 1;
                    v
                } else if idle_left > 0 && idle_track.is_some() {
                    idle_left -= 1;
                    if idle_at == N {
                        idle_at = 0;
                        idle.fill([0.; 2]);
                        let i = idle_track.unwrap_or(usize::MAX);
                        let synth = e.lanes.get_mut(i).and_then(|l| l.synth.as_mut());
                        if let Some(track) = e.p.tracks.get(i) {
                            if let (Some(synth), Some(slot)) = (synth, &track.instrument) {
                                synth.process(slot, &mut idle, 0.);
                                let gain = if track.mute {
                                    0.
                                } else {
                                    track.level * e.p.master
                                };
                                for v in idle.iter_mut().flatten() {
                                    *v *= gain;
                                }
                            } else if let Some(mut plug) = track
                                .instrument
                                .as_ref()
                                .and_then(|i| i.live.as_ref())
                                .and_then(|p| p.audio.try_lock().ok())
                            {
                                for c in &mut e.buf.inputs {
                                    c.fill(0.)
                                }
                                for c in &mut e.buf.outputs {
                                    c.fill(0.)
                                }
                                if plug.process_audio(&mut e.buf).is_ok() && !track.mute {
                                    for (j, pair) in idle.iter_mut().enumerate() {
                                        for k in 0..2 {
                                            let v = e.buf.outputs[k][j] * track.level * e.p.master;
                                            if v.is_finite() {
                                                pair[k] = v
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    idle_at += 1;
                    idle[idle_at - 1]
                } else {
                    [0.; 2]
                };
                if let Some((frames, index)) = preview.as_deref_mut().and_then(|p| p.as_mut()) {
                    if let Some(f) = frames.get(*index) {
                        for k in 0..2 {
                            v[k] += f[k]
                        }
                        *index += 1;
                    }
                }
                voices.mix(&e.p, hz, &mut v);
                if let Some(a) = mic.pop() {
                    if s.monitor.load(Relaxed) {
                        for i in 0..2 {
                            v[i] += a[i]
                        }
                    }
                }
                if ramp > 0. {
                    for i in 0..2 {
                        v[i] = v[i] * (1. - ramp) + held[i] * ramp
                    }
                    ramp -= 1. / 128.
                }
                // Before the guard, which goes on with its own gain.
                last = v.map(|x| if x.is_finite() { x } else { 0. });
                v = guard.apply(v).map(finite_sample);
                peak = peak.max(v[0].abs()).max(v[1].abs());
                o.fill(0.);
                o[0] = v[0];
                if ch > 1 {
                    o[1] = v[1]
                }
            }
            s.peak.fetch_max(peak.to_bits(), Relaxed);
            s.pos.store(pos, Relaxed);
            s.count.fetch_add(1, Relaxed);
        };
        let health = state.clone();
        let mut protected_render = move |out: &mut [f32]| {
            health.render_block(out, ch, hz, &mut render);
        };
        let stream = if let Some((d, cfg)) = wasapi {
            let (gaps, mut full, mut before) = (state.clone(), 0, 0);
            let stream = d
                .build_output_stream(
                    &cfg,
                    move |out: &mut [f32], _| {
                        // Windows asks for everything only when nothing was left to play.
                        if ran_dry(out.len(), &mut full, &mut before) && gaps.run.load(Relaxed) {
                            gaps.xruns.fetch_add(1, Relaxed);
                        }
                        if gaps.run.load(Relaxed) && gaps.song_at.load(Relaxed) == 0 {
                            // What is in the buffer already is played before this.
                            let queued = full.saturating_sub(out.len()) / ch.max(1);
                            gaps.song_at.store(clock() + queued as u64 * 1_000_000 / hz as u64, Relaxed);
                        }
                        protected_render(out)
                    },
                    move |_| {
                        er.errors.fetch_add(1, Relaxed);
                    },
                    None,
                )
                .map_err(err)?;
            stream.play().map_err(err)?;
            Output::Wasapi(stream)
        } else {
            native
                .unwrap()
                .start(buf, Box::new(protected_render), state.clone())?
        };
        Ok(Self {
            notes,
            state,
            hz,
            name: display,
            meters,
            costs,
            send,
            back,
            audition: preview_slot,
            _stream: stream,
            rec: None,
            monitor,
            reference,
        })
    }
    pub fn sync(&mut self, p: &Project) -> bool {
        while self.back.pop().is_ok() {}
        if self.send.slots() == 0 {
            return false;
        }
        let mut e = Engine::new(p, self.hz).live();
        // The guard at the end keeps the pitch editor from crackling.
        e.free = p.title == crate::pitch::ALONE;
        self.meters = e.lanes.iter().map(|l| l.peak.clone()).collect();
        self.costs = e.lanes.iter().map(|l| l.cost.clone()).collect();
        self.send.push(e).is_ok()
    }
    pub fn record(
        &mut self,
        name: &str,
        mono: bool,
        at: f32,
        track: &Track,
        bpm: f32,
        wet: bool,
        print: bool,
    ) -> Result<()> {
        if self.rec.is_some() || self.state.faulted.load(Relaxed) {
            return Err("Recording already active or audio needs to be reopened".into());
        }
        let mut fx = Fx::new(track, self.hz as f32, bpm);
        let track = track.clone();
        let input = self._stream.input()?;
        let (mut wasapi, mut rate) = (None, None);
        let ch = if let Some((ch, _)) = &input {
            *ch
        } else {
            let d = device(true, name)?;
            let cfg = d
                .default_input_config()
                .or_else(|_| d.default_output_config())
                .map_err(err)?
                .config();
            // Windows opens it only at its own rate, which may not be that of the output.
            rate = crate::rate::Rate::new(cfg.sample_rate.0, self.hz);
            let ch = cfg.channels as usize;
            wasapi = Some((d, cfg));
            ch
        };
        if ch == 0 {
            return Err("Invalid recording channel count".into());
        }
        // Nothing gets lost while a window of Windows holds everything up.
        let (mut tx, rx) = RingBuffer::new(self.hz as usize * 30);
        let s = self.state.clone();
        let er = s.clone();
        s.mic_at.store(0, Relaxed);
        // A song that plays already has no start that could be noted.
        s.song_at.store(if s.run.load(Relaxed) { UNKNOWN } else { 0 }, Relaxed);
        let mon = self.monitor.clone();

        let mut capture = move |data: &[f32]| {
            for a in data.chunks_exact(ch) {
                let f = [a[0], if mono || ch == 1 { a[0] } else { a[1] }].map(finite_sample);
                s.input
                    .fetch_max(f[0].abs().max(f[1].abs()).to_bits(), Relaxed);
                let mut keep = |f: Frame| {
                    let processed = if print || wet {
                        fx.apply(&track, f).map(finite_sample)
                    } else {
                        f
                    };
                    if tx.push(if print { processed } else { f }).is_err() {
                        s.errors.fetch_add(1, Relaxed);
                    }
                    if s.monitor.load(Relaxed) {
                        let _ = mon.push(if wet { processed } else { f });
                    }
                };
                match &mut rate {
                    Some(r) => r.push(f, |f| keep(f.map(finite_sample))),
                    None => keep(f),
                }
            }
        };
        let health = self.state.clone();
        let mut protected_capture = move |data: &[f32]| {
            health.guarded(|| capture(data));
        };
        let st = if let Some((d, cfg)) = wasapi {
            let first = self.state.clone();
            let st = d
                .build_input_stream(
                    &cfg,
                    move |data: &[f32], info| {
                        if first.mic_at.load(Relaxed) == 0 && !data.is_empty() {
                            // Windows notes when the microphone heard it.
                            let t = info.timestamp();
                            let lag = t.callback.duration_since(&t.capture).unwrap_or_default();
                            first.mic_at.store(clock().saturating_sub(lag.as_micros() as u64), Relaxed);
                        }
                        protected_capture(data)
                    },
                    move |_| {
                        er.errors.fetch_add(1, Relaxed);
                    },
                    None,
                )
                .map_err(err)?;
            st.play().map_err(err)?;
            Recording::Wasapi(st)
        } else {
            let (_, slot) = input.unwrap();
            *slot.lock().map_err(err)? = Some(Box::new(protected_capture));
            Recording::Native(slot)
        };
        self.rec = Some((st, rx, vec![], at));
        self.state.run.store(true, Relaxed);
        Ok(())
    }
    // Plays a sound on its own, from a place in it. None ends the one that plays.
    pub fn hear(&self, next: crate::guard::Preview) {
        if let Ok(mut now) = self.audition.lock() {
            crate::guard::change(&mut now, next, self.hz);
        }
    }
    pub fn drain(&mut self) {
        while self.back.pop().is_ok() {}
        // A finished preview would otherwise stay in memory until the next one.
        if let Ok(mut slot) = self.audition.try_lock() {
            if slot.as_ref().is_some_and(|(v, i)| *i >= v.len()) {
                *slot = None;
            }
        }
        if let Some((_, rx, v, _)) = &mut self.rec {
            while let Ok(f) = rx.pop() {
                v.push(f)
            }
        }
    }
}

#[cfg(test)]
mod callback_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn budget_uses_observed_frames_and_rate() {
        let s = State::default();
        s.render_timing(480, 48_000, Duration::from_millis(10));
        assert_eq!(s.overruns.load(Relaxed), 0);
        s.render_timing(441, 44_100, Duration::from_nanos(10_000_001));
        assert_eq!(s.overruns.load(Relaxed), 1);
        assert_eq!(s.render_us.load(Relaxed), 10_000);
        assert_eq!(s.block_frames.load(Relaxed), 441);
        // One call in four does the work of all of them.
        let s = State::default();
        for i in 0..200 {
            s.render_timing(64, 48000, std::time::Duration::from_micros(if i % 4 == 0 { 1600 } else { 0 }));
        }
        assert!((250..350).contains(&s.busy.load(Relaxed)), "{}", s.busy.load(Relaxed));
        let s = State::default();
        s.render_timing(441, 44100, std::time::Duration::from_millis(10));
        s.render_timing(441, 44100, std::time::Duration::from_micros(10_001));
        assert_eq!(s.xruns.load(Relaxed), 0);
    }

    #[test]
    fn a_take_knows_how_far_it_is_ahead() {
        let t = clock();
        assert!(t >= 60_000_000);
        assert_eq!(ahead(t, t + 35_000), Some(35.));
        assert_eq!(ahead(t + 12_000, t), Some(-12.));
        assert!(ahead(0, t).is_none() && ahead(t, 0).is_none() && ahead(t, UNKNOWN).is_none() && ahead(t, t + 9_000_000).is_none());
    }
    #[test]
    fn an_empty_buffer_is_a_dropout() {
        let count = |blocks: &[usize]| {
            let (mut full, mut before) = (0, 0);
            blocks.iter().filter(|n| ran_dry(**n, &mut full, &mut before)).count()
        };
        assert_eq!(count(&[1056, 480, 480, 528, 480]), 0);
        assert_eq!(count(&[1056, 480, 1056, 480, 480, 1056]), 2);
        assert_eq!(count(&[480; 9]), 0);
    }
    #[test]
    fn panic_mutes_partial_block_and_latches_fault() {
        let s = State::default();
        s.run.store(true, Relaxed);
        let mut out = [1.; 8];
        s.render_block(&mut out, 2, 48000, &mut |o| {
            o[0] = 0.8;
            panic!("synthetic DSP fault");
        });
        assert_eq!(out, [0.; 8]);
        assert!(s.faulted.load(Relaxed));
        assert!(!s.run.load(Relaxed));
        let mut called = false;
        out.fill(1.);
        s.render_block(&mut out, 2, 48000, &mut |_| called = true);
        assert!(!called);
        assert_eq!(out, [0.; 8]);
        assert_eq!(s.errors.load(Relaxed), 1);
    }

    #[test]
    fn sanitize_non_finite_samples() {
        assert_eq!(
            [f32::NAN, f32::INFINITY, -2., 0.25].map(finite_sample),
            [0., 0., -1., 0.25]
        );
    }
}
