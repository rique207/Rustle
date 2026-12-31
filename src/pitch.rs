use super::*;
use crate::ui::StudioButton as _;
use egui::*;
type Segment = (f32, f32, f32);
pub struct Pitch {
    pub track: usize,
    clip: Clip,
    player: Option<Audio>,
    pub original: bool,
    repeat: bool,
    cue: f32,

    rx: Receiver<Vec<Segment>>,
    notes: Option<Vec<Segment>>,
    drag: Option<(usize, f32)>,
    zoom: f32,
}
fn analyze(data: &[project::Frame], hz: u32, at: f32, bpm: f32) -> Vec<Segment> {
    let stride = (hz / 8000).max(1) as usize;
    let rate = hz as f32 / stride as f32;
    let hop = (hz / 40).max(1) as usize;
    let step = bpm / 600.;
    let mut notes: Vec<Segment> = vec![];
    for (n, window) in data.windows(hop * 2).step_by(hop).enumerate() {
        let mut samples = [0f32; 400];
        for (s, x) in samples.iter_mut().zip(window.iter().step_by(stride)) {
            *s = (x[0] + x[1]) * 0.5;
        }
        let mut best = 0.;
        let mut lag = 0;
        for k in ((rate / 950.) as usize).max(2)..((rate / 70.) as usize).min(178) {
            let (mut xy, mut norm) = (0., 0.);
            for j in 0..210 {
                let x = samples[j];
                let y = samples[j + k];
                xy += x * y;
                norm += x * x + y * y;
            }
            let score = 2. * xy / (norm + 0.001);
            if score < best && best > 0.82 {
                break;
            }
            if score > best {
                lag = k;
                best = score;
            }
        }
        if best < 0.72 || lag == 0 {
            continue;
        }
        let key = 69. + 12. * (rate / lag as f32 / 440.).log2();
        let start = at + n as f32 * step;
        if let Some(last) = notes.last_mut() {
            if (last.1 - start).abs() < step * 0.5 && (last.2 - key).abs() < 0.8 {
                last.1 = start + step;
                last.2 = last.2 * 0.85 + key * 0.15;
                continue;
            }
        }
        notes.push((start, start + step, key));
    }
    notes.retain(|a| a.1 - a.0 > step * 1.5);
    notes
}
impl Pitch {
    pub fn new(track: usize, c: &Clip, t: &Track, bpm: f32) -> Self {
        let (tx, rx) = channel();
        let data = t.audio.clone();
        let hz = t.hz;
        let at = c.at;
        let start = (c.offset * 15. / bpm * hz as f32 + t.start * data.len() as f32) as usize;
        let end = start
            .saturating_add((c.len * 15. / bpm * hz as f32) as usize)
            .min(data.len());
        std::thread::spawn(move || {
            let _ = tx.send(analyze(
                data.get(start..end).unwrap_or_default(),
                hz,
                at,
                bpm,
            ));
        });
        Self {
            track,
            clip: c.clone(),
            player: None,
            original: false,
            repeat: true,
            cue: c.at,
            rx,
            notes: None,
            drag: None,
            zoom: 0.5,
        }
    }
    pub fn active(&self) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| p.state.run.load(Relaxed))
    }
    pub fn silence(&mut self) {
        self.player = None;
    }
    fn solo(&self, project: &Project) -> Project {
        let mut p = Project::blank();
        p.bpm = project.bpm;
        p.master = 0.82;
        let parent = &project.tracks[self.track];
        let source = self.clip.source.as_deref().unwrap_or(parent);
        let mut t = source.clone();
        t.level = 1.;
        t.pan = 0.;
        t.mute = false;
        t.solo = false;
        t.bypass = true;
        t.inserts.clear();
        t.routing = Default::default();
        t.auto.clear();
        t.native = Default::default();
        t.pitch = if self.original { 0. } else { parent.pitch };
        if !self.original {
            t.native.lanes = parent
                .native
                .lanes
                .iter()
                .filter(|v| v.0 == "Pitch")
                .cloned()
                .collect();
        }
        let mut clip = self.clip.clone();
        clip.source = None;
        clip.muted = false;
        t.patterns = vec![parent.patterns.get(clip.pat).cloned().unwrap_or_default()];
        clip.pat = 0;
        p.bars = ((clip.at + clip.len) / 16.).ceil().max(1.) as usize;
        t.clips = vec![clip];
        p.tracks.push(t);
        p
    }
    pub fn start(&mut self, p: &Project, output: &str, driver:usize) -> project::Result<()> {
        let a = Audio::configured(&self.solo(p),driver,output,"",0)?;
        let step = 15. * a.hz as f32 / p.bpm;
        a.state.seek.store((self.cue * step) as u64 + 1, Relaxed);
        a.state
            .range_start
            .store((self.clip.at * step) as u64, Relaxed);
        a.state
            .range_end
            .store(((self.clip.at + self.clip.len) * step) as u64, Relaxed);
        a.state.single.store(!self.repeat, Relaxed);
        a.state.run.store(true, Relaxed);
        self.player = Some(a);
        Ok(())
    }
    pub fn refresh(&mut self, p: &Project) {
        if self.active() {
            let solo = self.solo(p);
            if let Some(a) = &mut self.player {
                a.sync(&solo);
            }
        }
    }
    pub fn show(
        &mut self,
        ctx: &Context,
        t: &mut Track,
        bpm: f32,
        busy: bool,
    ) -> (bool, bool, bool) {
        if self.notes.is_none() {
            self.notes = self.rx.try_recv().ok();
        }
        if !self.active() {
            self.silence();
        }
        let mut open = true;
        let mut changed = false;
        let mut toggle =
            !busy && !ctx.wants_keyboard_input() && ctx.input(|v| v.key_pressed(Key::Space));
        let active = self.active();
        let origin = self.clip.at;
        let length = self.clip.len.max(0.01);
        let head = self.player.as_ref().map_or(self.cue, |a| {
            a.state.pos.load(Relaxed) as f32 * bpm / (15. * a.hz as f32)
        });
        if active {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let name = |k: i32| {
            format!(
                "{}{}",
                ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
                    [k.rem_euclid(12) as usize],
                k.div_euclid(12) - 1
            )
        };
        crate::dialogs::Sheet::new("vocal-tuning",egui_phosphor::regular::MICROPHONE_STAGE,"Pitch editor").width(840f32.min(ctx.screen_rect().width()-60.)).show(ctx,ui::PAL[0],&mut open,|ui|{
 let accent=ui::PAL[0];let ink=ui.visuals().text_color();
 ui.horizontal(|ui|{
 if ui.enabled_button(!busy,Button::new(RichText::new(if active{"■  Stop"}else{"▶  Solo clip"}).strong().color(Color32::BLACK)).fill(accent).min_size(vec2(96.,29.))).on_hover_text("Space • Play just this clip").clicked(){toggle=true;}
 if ui.tab_button(self.repeat,"Loop").clicked(){self.repeat=!self.repeat;if let Some(a)=&self.player{a.state.single.store(!self.repeat,Relaxed);}}
 ui.separator();

 ui.choice(&mut self.original,true,"Original");
 ui.choice(&mut self.original,false,"Tuned");

 ui.separator();ui.label(RichText::new(format!("{:05.2} s",((head-origin)*15./bpm).max(0.))).monospace().color(accent));
 ui.with_layout(Layout::right_to_left(Align::Center),|ui|{ui.add(Slider::new(&mut self.zoom,0.5..=160.).logarithmic(true).show_value(false).text("Zoom"));if ui.key_button("Fit").clicked(){self.zoom=0.5;}});
 });
 ui.separator();
 ui.horizontal(|ui|{ui.strong(&t.name);ui.separator();ui.weak("Click ruler to cue   ·   Drag notes to tune   ·   Right-click to reset");});
 let Some(notes)=&self.notes else{ui.spinner();ui.label("Detecting pitches…");return};
 if notes.is_empty(){ui.label("No stable notes detected. Choose a dry solo voice.");return}
 let top=notes.iter().map(|n|n.2).fold(0.,f32::max).ceil()+5.;
 let bottom=notes.iter().map(|n|n.2).fold(127.,f32::min).floor()-5.;
 let width=(ui.available_width()-62.).max(200.);
 let scale=self.zoom.max(width/length);
 let rh=((ui.available_height()-55.)/(top-bottom)).clamp(17.,29.);
 ScrollArea::both().auto_shrink([false,false]).max_height((ui.available_height()-30.).max(160.)).show(ui,|ui|{
 let size=vec2(length*scale+48.,(top-bottom)*rh+26.);
 let (r,_)=ui.allocate_exact_size(size,Sense::hover());let p=ui.painter_at(r);
 let ox=r.left()+48.;let oy=r.top()+26.;
 let ruler=Rect::from_min_max(pos2(ox,r.top()),pos2(r.right(),oy));
 p.rect_filled(r,3,ui.visuals().extreme_bg_color);ui::relief(&p,ruler);
 let seek=ui.interact(ruler,ui.id().with("cue"),Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
 if let Some(pos)=seek.interact_pointer_pos(){self.cue=origin+((pos.x-ox)/scale).clamp(0.,length-0.001);if let Some(a)=&self.player{a.state.seek.store((self.cue*15.*a.hz as f32/bpm) as u64+1,Relaxed);}}
 for k in bottom as i32..top as i32{
 let y=oy+(top-k as f32-1.)*rh;
 let black=matches!(k.rem_euclid(12),1|3|6|8|10);
 if !black{p.rect_filled(Rect::from_min_size(pos2(ox,y),vec2(size.x-48.,rh)),0,ink.gamma_multiply(0.052));}
 let key=Rect::from_min_size(pos2(r.left(),y),vec2(46.,rh-1.));
 p.rect_filled(key,2,if black{ui::rgb(38,42,49)}else{ui::rgb(193,200,209)});
 p.text(key.center(),Align2::CENTER_CENTER,name(k),FontId::monospace(11.),if black{Color32::WHITE}else{Color32::BLACK});
 p.hline(ox..=r.right(),y,(1.,ink.gamma_multiply(0.06)));}
 let tick=(65./scale).ceil().max(1.);
 for i in 0..=(length/tick)as usize{let x=ox+i as f32*tick*scale;p.vline(x,r.y_range(),(1.,ink.gamma_multiply(0.1)));p.text(pos2(x+5.,oy-13.),Align2::LEFT_CENTER,format!("{:.2}s",i as f32*tick*15./bpm),FontId::monospace(10.),ui::sub(ui));}
 for (j,&(a,b,key)) in notes.iter().enumerate(){
 let delta=t.native.lanes.iter().find(|v|v.0=="Pitch").and_then(|v|v.3.iter().find(|x|(x[0]-a).abs()<0.0001).map(|p|v.1+p[1]*(v.2-v.1))).unwrap_or(0.);
 let bar=Rect::from_min_size(pos2(ox+(a-origin)*scale,oy+(top-key-delta-1.)*rh),vec2(((b-a)*scale-1.).max(4.),rh-2.));
 if !ui.is_rect_visible(bar)&&self.drag.map(|x|x.0)!=Some(j){continue}
 let resp=ui.interact(bar,ui.id().with(j),Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeVertical);
 if delta.abs()>0.05{p.rect_stroke(bar.translate(vec2(0.,delta*rh)),3,(1.,accent.gamma_multiply(0.45)),StrokeKind::Inside);}
 p.rect_filled(bar.translate(vec2(0.,2.)),4,Color32::from_black_alpha(95));
 p.rect_filled(bar,4,if resp.hovered()||resp.dragged(){ui::PAL[2]}else{accent});
 ui::relief(&p,bar.shrink(1.));
 if bar.width()>30.{p.text(bar.center(),Align2::CENTER_CENTER,name((key+delta).round()as i32),FontId::monospace(11.),Color32::BLACK);}
 if resp.drag_started(){self.drag=Some((j,delta));}
 if resp.dragged()||resp.secondary_clicked(){
 let value=if resp.secondary_clicked(){0.}else{let dy=ui.input(|s|s.pointer.interact_pos().unwrap_or_default()-s.pointer.press_origin().unwrap_or_default()).y;
 ((key+self.drag.map_or(0.,|x|x.1)-dy/rh).round()-key).clamp(-12.,12.)};
 if !t.native.lanes.iter().any(|v|v.0=="Pitch"){t.native.lanes.push(("Pitch".into(),-24.,24.,vec![]));}
 let lane=t.native.lanes.iter_mut().find(|v|v.0=="Pitch").unwrap();let u=(value+24.)/48.;
 lane.3.retain(|x|x[0]<a-0.001||x[0]>b-0.002);
 lane.3.extend([[a-0.001,0.5],[a,u],[b-0.003,u],[b-0.002,0.5]]);lane.3.sort_by(|x,y|x[0].total_cmp(&y[0]));changed=true;
 }
 }
 p.vline(ox+(head-origin)*scale,r.y_range(),(1.5,accent));
 });
 ui.weak("Edits write to the track Pitch automation lane, including any overlapping clips.");
 });
        (open, changed, toggle)
    }
}
#[test]
fn detect() {
    let x: Vec<_> = (0..48000)
        .map(|i| [(i as f32 * 440. * std::f32::consts::TAU / 48000.).sin(); 2])
        .collect();
    let n = analyze(&x, 48000, 0., 120.);
    assert!((n[0].2 - 69.).abs() < 0.5);
}

#[test]
fn isolated_clip_and_tuning() {
    let mut p = Project::blank();
    let rate = 48000;
    let mut vocal = Track::sample(
        "Voice".into(),
        (0..rate)
            .map(|i| [(i as f32 * 440. * std::f32::consts::TAU / rate as f32).sin() * 0.2; 2])
            .collect(),
        rate,
        120.,
        0.,
    );
    p.bpm = 120.;
    let clip = vocal.clips[0].clone();
    vocal.clips.push(clip.clone());
    vocal.mute = true;
    vocal.routing.parent = Some(1);
    vocal
        .native
        .lanes
        .push(("Pitch".into(), -24., 24., vec![[0., 0.75]]));
    p.tracks.push(vocal);
    p.tracks.push(Track::new(Sound::Keys, 1));
    let mut editor = Pitch::new(0, &clip, &p.tracks[0], p.bpm);
    for original in [true, false] {
        editor.original = original;
        let solo = editor.solo(&p);
        assert_eq!(solo.tracks.len(), 1);
        assert_eq!(solo.tracks[0].clips.len(), 1);
        assert!(solo.tracks[0].routing.parent.is_none());
        let mut e = Engine::new(&solo, rate);
        let mut prev = 0.;
        let mut crossings = 0;
        for i in 0..48000 {
            let x = e.frame(i, false)[0];
            if x > 0. && prev <= 0. {
                crossings += 1;
            }
            prev = x;
        }
        assert!(
            (crossings - if original { 440i32 } else { 880i32 }).abs() < 45,
            "{crossings}"
        );
    }
    assert!(p.tracks[0].mute);
}
