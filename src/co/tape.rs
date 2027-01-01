// A recording that is still running, for the others: small marks of how loud it is. The
// sound itself goes when it is finished, like any other.
use super::{net::Msg, view::{called, color, Lanes}};
use crate::Studio;
use eframe::egui::*;
use serde::{Deserialize, Serialize};
use std::time::Instant;

// Pieces of 64 frames in one mark, which is about 10 ms.
const PIECES: usize = 8;
const ONCE: usize = 4096;
// More than ten hours.
const MOST: usize = 4 << 20;

#[derive(Clone, Serialize, Deserialize)]
pub struct Piece {
    track: u64,
    // Where it began and how long a mark is, in steps.
    at: f32,
    each: f32,
    from: u32,
    marks: Vec<[i8; 2]>,
}
#[derive(Default)]
pub struct Tape {
    track: u64,
    at: f32,
    each: f32,
    marks: Vec<[i8; 2]>,
}
impl Tape {
    fn add(&mut self, p: Piece) {
        let from = p.from as usize;
        let sound = p.at.is_finite() && p.each.is_finite() && p.each > 0.;
        if !sound || from > MOST || p.marks.len() > ONCE {
            return;
        }
        // What was lost on the way stays silent.
        self.marks.resize(from, [0; 2]);
        self.marks.extend(p.marks);
        (self.track, self.at, self.each) = (p.track, p.at, p.each);
    }
    #[cfg(any(test, feature = "png"))]
    pub fn of(track: u64, at: f32, each: f32, marks: Vec<[i8; 2]>) -> Self {
        Self { track, at, each, marks }
    }
    #[cfg(test)]
    pub fn seen(&self) -> (u64, f32, &[[i8; 2]]) {
        (self.track, self.at, &self.marks)
    }
}
// What was sent of the own one, when, and to how many people.
#[derive(Default)]
pub struct Sent(usize, Option<Instant>, usize);

impl Studio {
    pub fn co_tape(&mut self) {
        // The finished take is there, so the marks have done their work.
        if self.co.hollow.is_empty() {
            let p = &self.p;
            self.co.tapes.retain(|_, t| p.tracks.iter().find(|x| x.id == t.track).is_none_or(|x| x.clips.is_empty()));
        }
        let Some((hz, at)) = self.a.as_ref().and_then(|a| Some((a.hz, a.rec.as_ref()?.3))) else {
            self.co.taped = Sent::default();
            return;
        };
        self.co_tape_out(hz, at);
    }
    pub fn co_tape_out(&mut self, hz: u32, at: f32) {
        let Some(track) = self.p.tracks.get(self.recording_lane).map(|t| t.id).filter(|t| *t > super::doc::BUS) else { return };
        let many = self.co.people.len();
        if !self.co.live || many < 2 {
            return;
        }
        let s = &mut self.co.taped;
        // Somebody new gets all of it.
        if s.2 != many || s.0 * PIECES > self.record_peaks.len() {
            *s = Sent(0, None, many);
        }
        if s.1.is_some_and(|t| t.elapsed().as_millis() < 60) {
            return;
        }
        let from = s.0;
        let marks: Vec<[i8; 2]> = self.record_peaks[from * PIECES..]
            .chunks_exact(PIECES)
            // The last piece may still grow.
            .take((self.record_peaks.len().saturating_sub(1) / PIECES).saturating_sub(from).min(ONCE))
            .map(|c| c.iter().fold([0f32; 2], |q, v| [q[0].min(v[0]), q[1].max(v[1])]).map(|v| (v * 127.) as i8))
            .collect();
        if marks.is_empty() {
            return;
        }
        *s = Sent(from + marks.len(), Some(Instant::now()), many);
        let each = (64 * PIECES) as f32 * self.p.bpm / (15. * hz as f32);
        let m = Msg::Tape { who: 0, piece: Piece { track, at, each, from: from as u32, marks } };
        let Some(n) = &self.co.net else { return };
        if self.co.guest {
            n.send(0, &m);
        } else {
            n.everybody(&m);
        }
    }
    pub(super) fn co_taped(&mut self, who: u32, piece: Piece) {
        if who != self.co.me {
            self.co.tapes.entry(who).or_default().add(piece);
        }
    }
    pub(super) fn co_tapes(&self, ui: &Ui, l: &Lanes) {
        let p = ui.painter_at(l.body);
        for who in self.co.others() {
            let Some(t) = self.co.tapes.get(&who.id) else { continue };
            let Some(top) = self.p.tracks.iter().position(|x| x.id == t.track).and_then(|i| l.tops.get(i)).filter(|y| **y > -50000.) else { continue };
            let c = color(who);
            let each = t.each * l.step;
            let r = Rect::from_min_size(pos2(l.start + t.at * l.step, top + 2.), vec2((t.marks.len() as f32 * each).max(2.), l.row - 5.));
            if !r.intersects(l.body) {
                continue;
            }
            p.rect_filled(r, 3, Color32::from_rgb(24, 24, 28));
            p.rect_filled(r, 3, c.gamma_multiply(0.26));
            let head = Rect::from_min_size(r.min, vec2(r.width(), 14.));
            p.rect_filled(head, 2, c);
            p.with_clip_rect(head.intersect(l.body)).text(head.min + vec2(4., 1.), Align2::LEFT_TOP, format!("REC  {}", crate::lang::own(&called(who))), FontId::proportional(11.), Color32::BLACK);
            let (mid, h) = (r.center().y + 6., (r.height() - 16.).max(2.) * 0.49);
            let px = ui.ctx().pixels_per_point();
            for k in (l.body.left() - r.left()).max(0.) as usize..(l.body.right() - r.left()).min(r.width()).max(0.) as usize {
                let first = (k as f32 / each) as usize;
                let end = (((k + 1) as f32 / each).ceil() as usize).min(t.marks.len());
                if first >= end {
                    continue;
                }
                let [lo, hi] = t.marks[first..end].iter().fold([0i8; 2], |q, v| [q[0].min(v[0]), q[1].max(v[1])]).map(|v| v as f32 / 127.);
                p.vline(((r.left() + k as f32) * px).round() / px, mid - h * hi.max(0.01)..=mid - h * lo.min(-0.01), (1.2, c.lerp_to_gamma(Color32::WHITE, 0.55)));
            }
        }
    }
}
