// Windows that show a blurred version of what is under them. The part of the screen below a
// window is copied right before the window is painted, halved a few times, enlarged again and
// drawn with the shape of the window. Nothing here runs while windows are solid.
use eframe::{egui::*, egui_glow, glow, glow::HasContext as _};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

const LEVELS: usize = 6;
static BROKEN: AtomicBool = AtomicBool::new(false);
static GPU: Mutex<Option<Gpu>> = Mutex::new(None);
// The driver could not do it. Windows then use the blurred background, or stay solid.
pub fn broken() -> bool {
    BROKEN.load(Ordering::Relaxed)
}
#[cfg(feature = "png")]
pub static COST: Mutex<Vec<[f32; 2]>> = Mutex::new(vec![]);

#[derive(Clone, PartialEq)]
pub struct Pane {
    pub tint: Color32,
    pub amount: f32,
    pub limits: [f32; 2],
    // Points.
    pub blur: f32,
    pub rim: f32,
    pub dark: bool,
}
struct Gpu {
    small: glow::Program,
    large: glow::Program,
    lens: glow::Program,
    line: glow::Program,
    empty: glow::VertexArray,
    // Each half as wide as the one before it. The first one may have the full size.
    tex: Vec<(glow::Texture, glow::Framebuffer)>,
    size: [i32; 2],
    full: bool,
    steps: u32,
    // Where the numbers of the programs are. To ask for a name is slow.
    names: std::collections::HashMap<(glow::Program, &'static str), Option<glow::UniformLocation>>,
}
fn place(names: &mut std::collections::HashMap<(glow::Program, &'static str), Option<glow::UniformLocation>>, gl: &glow::Context, program: glow::Program, name: &'static str) -> Option<glow::UniformLocation> {
    names.entry((program, name)).or_insert_with(|| unsafe { gl.get_uniform_location(program, name) }).clone()
}

const VERTEX: &str = "void main(){vec2 p=vec2(float((gl_VertexID&1)*4-1),float((gl_VertexID&2)*2-1));gl_Position=vec4(p,0.,1.);}";
// Texels outside of the copied part are old, so `within` keeps every sample inside.
const SMALL: &str = "uniform sampler2D from; uniform vec2 texel; uniform vec4 within; uniform float reach; out vec4 color;
vec3 get(vec2 p){return texture(from,clamp(p,within.xy,within.zw)*texel).rgb;}
void main(){vec2 p=gl_FragCoord.xy*2.;
vec3 c=get(p)*4.+get(p+vec2(reach))+get(p-vec2(reach))+get(p+vec2(reach,-reach))+get(p+vec2(-reach,reach));
color=vec4(c/8.,1.);}";
const LARGE: &str = "uniform sampler2D from; uniform vec2 texel; uniform vec4 within; uniform float reach; out vec4 color;
vec3 get(vec2 p){return texture(from,clamp(p,within.xy,within.zw)*texel).rgb;}
void main(){vec2 p=gl_FragCoord.xy*.5; float r=reach*.5;
vec3 c=get(p+vec2(-r*2.,0.))+get(p+vec2(r*2.,0.))+get(p+vec2(0.,-r*2.))+get(p+vec2(0.,r*2.))
+(get(p+vec2(-r,r))+get(p+vec2(r,r))+get(p+vec2(r,-r))+get(p-vec2(r)))*2.;
color=vec4(c/12.,1.);}";
const LENS: &str = "uniform sampler2D soft; uniform sampler2D near; uniform vec4 texel; uniform vec4 within; uniform vec4 box;
uniform float corner; uniform vec4 tint; uniform vec2 limits; uniform vec4 look; out vec4 color;
float edge(vec2 p,float r){vec2 q=abs(p)-box.zw+r;return min(max(q.x,q.y),0.)+length(max(q,0.))-r;}
vec3 at(sampler2D t,vec2 p,vec2 k){return texture(t,clamp(p,within.xy,within.zw)*k).rgb;}
void main(){
vec2 p=gl_FragCoord.xy-box.xy;
float cover=clamp(.5-edge(p,corner),0.,1.);
if(cover<=0.)discard;
float rim=look.x, life=look.y, px=look.z, dark=look.w;
vec3 c=at(soft,gl_FragCoord.xy,texel.xy);
float light=0.;
if(rim>0.){
 // A bead of thick glass runs around the window: light bends there, colors part a little.
 float band=13.*px, r=min(max(corner,band),min(box.z,box.w));
 vec2 q=abs(p)-box.zw+r;
 vec2 n=(max(q.x,q.y)>0.?normalize(max(q,vec2(0.))+1e-4):(q.x>q.y?vec2(1.,0.):vec2(0.,1.)))*sign(p+1e-4);
 float d=edge(p,r), t=clamp(1.+d/band,0.,1.);
 float bend=(1.-sqrt(max(1.-t*t,0.)))*band*2.6*rim;
 vec2 go=gl_FragCoord.xy-n*bend;
 vec3 clear=vec3(at(near,go+n*bend*.07,texel.zw).r,at(near,go,texel.zw).g,at(near,go-n*bend*.07,texel.zw).b);
 c=mix(c,clear,smoothstep(0.,.55,t)*.85);
 light=t*t*.035*rim;
}
float grey=dot(c,vec3(.3,.59,.11));
c=mix(vec3(grey),c,1.2);
c=clamp(mix(c,tint.rgb,tint.a),0.,1.);
float l=dot(pow(c,vec3(2.2)),vec3(.2126,.7152,.0722));
if(l>limits.y)c*=pow(limits.y/l,1./2.2);
else if(l<limits.x)c=pow(mix(pow(c,vec3(2.2)),vec3(1.),(limits.x-l)/(1.-l)),vec3(1./2.2));
c+=light*mix(.7,1.,dark);
vec3 h=fract(vec3(gl_FragCoord.xyx)*.1031);h+=dot(h,h.yzx+33.33);
c+=(fract((h.x+h.y)*h.z)-.5)*(1.+3.*rim)/255.;
color=vec4(c,1.)*cover*life;}";

// The bright line along the edge. It comes after everything in the window, because headers and
// side bars reach the edge and would cover parts of it. Added to what is there, never darker.
const LINE: &str = "uniform vec4 box; uniform float corner; uniform vec4 look; out vec4 color;
float edge(vec2 p,float r){vec2 q=abs(p)-box.zw+r;return min(max(q.x,q.y),0.)+length(max(q,0.))-r;}
void main(){
vec2 p=gl_FragCoord.xy-box.xy;
float px=look.z, e=edge(p,corner), cover=clamp(.5-e,0.,1.);
if(cover<=0.||e<-2.*px)discard;
float r=min(max(corner,13.*px),min(box.z,box.w));
vec2 q=abs(p)-box.zw+r;
vec2 n=(max(q.x,q.y)>0.?normalize(max(q,vec2(0.))+1e-4):(q.x>q.y?vec2(1.,0.):vec2(0.,1.)))*sign(p+1e-4);
float sun=dot(n,normalize(vec2(-.55,.83)));
float light=smoothstep(-1.7*px,-.4*px,e)*(.1+.34*pow(max(sun,0.),2.)+.16*pow(max(-sun,0.),3.))*look.x;
color=vec4(vec3(light*mix(.7,1.,look.w)),0.)*cover*look.y;}";

impl Pane {
    pub fn line(&self, rect: Rect, corner: f32, alpha: u8) -> Shape {
        let pane = self.clone();
        let draw = move |info: PaintCallbackInfo, p: &egui_glow::Painter| {
            step(p.gl(), |g, gl| unsafe { g.shine(gl, &info, &pane, corner, alpha as f32 / 255.) })
        };
        Shape::Callback(epaint::PaintCallback { rect, callback: Arc::new(egui_glow::CallbackFn::new(draw)) })
    }
    // The first shape copies the screen, the second one draws the glass.
    pub fn shapes(&self, rect: Rect, corner: f32, alpha: u8) -> [Shape; 2] {
        let make = |f: Box<dyn Fn(PaintCallbackInfo, &egui_glow::Painter) + Sync + Send>| {
            Shape::Callback(epaint::PaintCallback { rect, callback: Arc::new(egui_glow::CallbackFn::new(f)) })
        };
        let (a, b) = (self.clone(), self.clone());
        [
            make(Box::new(move |info, p| step(p.gl(), |g, gl| unsafe { g.grab(gl, &info, a.blur) }))),
            make(Box::new(move |info, p| {
                step(p.gl(), |g, gl| unsafe { g.lens(gl, &info, &b, corner, alpha as f32 / 255.) });
                if broken() {
                    unsafe { b.flat(p.gl(), &info, alpha) }
                }
            })),
        ]
    }
    // The frame in which the driver turned out not to be able to do it.
    unsafe fn flat(&self, gl: &glow::Context, info: &PaintCallbackInfo, alpha: u8) {
        if alpha == 255 {
            let v = info.viewport_in_pixels();
            let c = self.tint.to_array().map(|v| v as f32 / 255.);
            gl.scissor(v.left_px, v.from_bottom_px, v.width_px, v.height_px);
            gl.clear_color(c[0], c[1], c[2], 1.);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
    }
}
fn step(gl: &glow::Context, f: impl FnOnce(&mut Gpu, &glow::Context) -> Result<(), String>) {
    if broken() {
        return;
    }
    let mut gpu = GPU.lock().unwrap();
    #[cfg(feature = "png")]
    let (start, query) = unsafe {
        // Asking for it holds up the picture, so only a picture that is looked at does that.
        let q = std::env::var_os("RUSTLE_BENCH").is_none().then(|| gl.create_query().unwrap());
        if let Some(q) = q {
            gl.begin_query(glow::TIME_ELAPSED, q);
        }
        (std::time::Instant::now(), q)
    };
    let run = || {
        // Asking for errors makes the processor wait for the graphics card, several times in
        // every picture. A driver that can not do it shows that at once.
        let look = gpu.as_ref().is_none_or(|g| g.steps < 60);
        // What others left behind is not our fault.
        if look {
            (0..8).take_while(|_| unsafe { gl.get_error() } != glow::NO_ERROR).count();
        }
        if gpu.is_none() {
            *gpu = Some(unsafe { Gpu::new(gl)? });
        }
        let g = gpu.as_mut().unwrap();
        g.steps = g.steps.saturating_add(1);
        f(g, gl)?;
        if !look {
            return Ok(());
        }
        match unsafe { gl.get_error() } {
            glow::NO_ERROR => Ok(()),
            e => Err(format!("OpenGL error {e:#x}")),
        }
    };
    if let Err(e) = run() {
        eprintln!("Glass is off: {e}");
        BROKEN.store(true, Ordering::Relaxed);
    }
    #[cfg(feature = "png")]
    unsafe {
        let mine = start.elapsed().as_secs_f32() * 1000.;
        let card = query.map_or(0., |q| {
            gl.end_query(glow::TIME_ELAPSED);
            let card = gl.get_query_parameter_u32(q, glow::QUERY_RESULT) as f32 / 1e6;
            gl.delete_query(q);
            card
        });
        COST.lock().unwrap().push([card, mine]);
    }
}
unsafe fn program(gl: &glow::Context, body: &str) -> Result<glow::Program, String> {
    let version = egui_glow::ShaderVersion::get(gl);
    if !version.is_new_shader_interface() {
        return Err("OpenGL is too old".into());
    }
    let p = gl.create_program()?;
    for (kind, text) in [(glow::VERTEX_SHADER, VERTEX), (glow::FRAGMENT_SHADER, body)] {
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, &format!("{}precision highp float;precision highp int;\n{text}", version.version_declaration()));
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            return Err(gl.get_shader_info_log(s));
        }
        gl.attach_shader(p, s);
        gl.delete_shader(s);
    }
    gl.link_program(p);
    if gl.get_program_link_status(p) {
        Ok(p)
    } else {
        Err(gl.get_program_info_log(p))
    }
}
// Left, bottom, right, top in pixels, grown by `more` and cut at the edges of the screen.
fn area(info: &PaintCallbackInfo, more: i32) -> [i32; 4] {
    let v = info.viewport_in_pixels();
    let [w, h] = info.screen_size_px.map(|v| v as i32);
    // Even numbers, so that halves line up from frame to frame and nothing shimmers.
    [
        (v.left_px - more).clamp(0, w) & !63,
        (v.from_bottom_px - more).clamp(0, h) & !63,
        (v.left_px + v.width_px + more).clamp(0, w),
        (v.from_bottom_px + v.height_px + more).clamp(0, h),
    ]
}
// How many times the picture is halved, and how far the samples are spread at each step.
fn plan(blur: f32) -> (usize, f32) {
    let n = (blur / 1.6).max(1.).log2().ceil().clamp(1., (LEVELS - 1) as f32);
    (n as usize, (blur / (1.6 * n.exp2())).clamp(0.5, 1.) * 1.6)
}
// The window in whole pixels: center and half size, from the same edges that cut it.
fn frame(info: &PaintCallbackInfo) -> [f32; 4] {
    let (r, k) = (info.viewport, info.pixels_per_point);
    let [l, t, e, b] = [r.left(), r.top(), r.right(), r.bottom()].map(|v| (v * k).round());
    [(l + e) / 2., info.screen_size_px[1] as f32 - (t + b) / 2., (e - l) / 2., (b - t) / 2.]
}
// Cuts drawing to the window and its clip. False when nothing of it is on the screen.
unsafe fn cut_to(gl: &glow::Context, info: &PaintCallbackInfo) -> bool {
    let (v, c) = (info.viewport_in_pixels(), info.clip_rect_in_pixels());
    let x = [v.left_px.max(c.left_px), (v.left_px + v.width_px).min(c.left_px + c.width_px)];
    let y = [v.from_bottom_px.max(c.from_bottom_px), (v.from_bottom_px + v.height_px).min(c.from_bottom_px + c.height_px)];
    if x[0] >= x[1] || y[0] >= y[1] {
        return false;
    }
    gl.enable(glow::SCISSOR_TEST);
    gl.scissor(x[0], y[0], x[1] - x[0], y[1] - y[0]);
    true
}
impl Gpu {
    unsafe fn shine(&mut self, gl: &glow::Context, info: &PaintCallbackInfo, pane: &Pane, corner: f32, life: f32) -> Result<(), String> {
        if !cut_to(gl, info) {
            return Ok(());
        }
        let [sw, sh] = info.screen_size_px.map(|v| v as i32);
        gl.viewport(0, 0, sw, sh);
        gl.enable(glow::BLEND);
        gl.bind_vertex_array(Some(self.empty));
        gl.use_program(Some(self.line));
        let program = self.line;
        let mut at = |name| place(&mut self.names, gl, program, name);
        let b = frame(info);
        gl.uniform_4_f32(at("box").as_ref(), b[0], b[1], b[2], b[3]);
        gl.uniform_1_f32(at("corner").as_ref(), corner * info.pixels_per_point);
        gl.uniform_4_f32(at("look").as_ref(), pane.rim, life, info.pixels_per_point, pane.dark as u8 as f32);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        Ok(())
    }
    unsafe fn new(gl: &glow::Context) -> Result<Self, String> {
        Ok(Self {
            small: program(gl, SMALL)?,
            large: program(gl, LARGE)?,
            lens: program(gl, LENS)?,
            line: program(gl, LINE)?,
            empty: gl.create_vertex_array()?,
            tex: vec![],
            size: [0; 2],
            full: false,
            steps: 0,
            names: Default::default(),
        })
    }
    // Pixels of the screen per texel of a level.
    fn unit(&self, level: usize) -> i32 {
        if self.full { 1 << level } else { 2 << level }
    }
    fn extent(&self, level: usize) -> [i32; 2] {
        self.size.map(|v| (v / self.unit(level)).max(1))
    }
    unsafe fn reserve(&mut self, gl: &glow::Context, screen: [u32; 2], full: bool) -> Result<(), String> {
        let want = screen.map(|v| (v as i32 + 63) & !63);
        // Two windows of the system can take turns. The larger one decides.
        let size = [want[0].max(self.size[0]), want[1].max(self.size[1])];
        if size == self.size && full <= self.full && !self.tex.is_empty() {
            return Ok(());
        }
        for (t, f) in self.tex.drain(..) {
            gl.delete_texture(t);
            gl.delete_framebuffer(f);
        }
        self.size = size;
        self.full |= full;
        for level in 0..LEVELS {
            let t = gl.create_texture()?;
            let f = gl.create_framebuffer()?;
            let [w, h] = self.extent(level);
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            for (k, v) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                w,
                h,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(f));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(t), 0);
            let state = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            self.tex.push((t, f));
            if state != glow::FRAMEBUFFER_COMPLETE {
                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                return Err(format!("Framebuffer {state:#x}"));
            }
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        Ok(())
    }
    unsafe fn grab(&mut self, gl: &glow::Context, info: &PaintCallbackInfo, blur: f32) -> Result<(), String> {
        let blur = blur * info.pixels_per_point;
        self.reserve(gl, info.screen_size_px, blur < 4.)?;
        let cut = area(info, (blur * 2.5) as i32 + 2);
        if cut[0] >= cut[2] || cut[1] >= cut[3] {
            return Ok(());
        }
        let unit = self.unit(0);
        // The scissor would cut the copy as well.
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::BLEND);
        gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
        gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.tex[0].1));
        let to = cut.map(|v| v / unit);
        gl.blit_framebuffer(
            cut[0], cut[1], to[2] * unit, to[3] * unit, to[0], to[1], to[2], to[3],
            glow::COLOR_BUFFER_BIT,
            glow::LINEAR,
        );
        gl.enable(glow::SCISSOR_TEST);
        gl.bind_vertex_array(Some(self.empty));
        gl.active_texture(glow::TEXTURE0);
        let (n, reach) = plan(blur / unit as f32);
        for i in 1..=n {
            self.pass(gl, self.small, i - 1, i, cut, reach);
        }
        for i in (1..n).rev() {
            self.pass(gl, self.large, i + 1, i, cut, reach);
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        Ok(())
    }
    unsafe fn pass(&mut self, gl: &glow::Context, program: glow::Program, from: usize, to: usize, cut: [i32; 4], reach: f32) {
        let ([w, h], [fw, fh]) = (self.extent(to), self.extent(from));
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.tex[to].1));
        gl.viewport(0, 0, w, h);
        let c = cut.map(|v| v / self.unit(to));
        gl.scissor(c[0], c[1], c[2] - c[0] + 1, c[3] - c[1] + 1);
        gl.use_program(Some(program));
        gl.bind_texture(glow::TEXTURE_2D, Some(self.tex[from].0));
        let mut names = std::mem::take(&mut self.names);
        let mut at = |name| place(&mut names, gl, program, name);
        gl.uniform_1_i32(at("from").as_ref(), 0);
        gl.uniform_2_f32(at("texel").as_ref(), 1. / fw as f32, 1. / fh as f32);
        gl.uniform_1_f32(at("reach").as_ref(), reach);
        let c = self.within(cut, from);
        gl.uniform_4_f32(at("within").as_ref(), c[0], c[1], c[2], c[3]);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        self.names = names;
    }
    // Centers of the outermost texels of a level that belong to the copied part.
    fn within(&self, cut: [i32; 4], level: usize) -> [f32; 4] {
        let u = self.unit(level);
        let f = |a: i32, b: i32| ((a / u) as f32 + 0.5, ((b / u) as f32 - 0.5).max((a / u) as f32 + 0.5));
        let ((l, r), (b, t)) = (f(cut[0], cut[2]), f(cut[1], cut[3]));
        [l, b, r, t]
    }
    unsafe fn lens(&mut self, gl: &glow::Context, info: &PaintCallbackInfo, pane: &Pane, corner: f32, life: f32) -> Result<(), String> {
        if self.tex.is_empty() {
            return Ok(());
        }
        let ppp = info.pixels_per_point;
        let blur = pane.blur * ppp;
        let cut = area(info, (blur * 2.5) as i32 + 2);
        let [sw, sh] = info.screen_size_px.map(|v| v as i32);
        if !cut_to(gl, info) {
            return Ok(());
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.viewport(0, 0, sw, sh);
        gl.enable(glow::BLEND);
        gl.bind_vertex_array(Some(self.empty));
        gl.use_program(Some(self.lens));
        let mut names = std::mem::take(&mut self.names);
        let program = self.lens;
        let mut at = |name| place(&mut names, gl, program, name);
        // Level 1 holds the finished blur, level 0 the screen as it was copied.
        for (i, (name, level)) in [("soft", 1), ("near", 0)].into_iter().enumerate() {
            gl.active_texture(glow::TEXTURE0 + i as u32);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.tex[level].0));
            gl.uniform_1_i32(at(name).as_ref(), i as i32);
        }
        let k = |level| self.extent(level).map(|v| 1. / (v * self.unit(level)) as f32);
        let (a, b) = (k(1), k(0));
        gl.uniform_4_f32(at("texel").as_ref(), a[0], a[1], b[0], b[1]);
        let u = self.unit(1) as f32;
        let w = self.within(cut, 1).map(|v| v * u);
        gl.uniform_4_f32(at("within").as_ref(), w[0], w[1], w[2], w[3]);
        let b = frame(info);
        gl.uniform_4_f32(at("box").as_ref(), b[0], b[1], b[2], b[3]);
        gl.uniform_1_f32(at("corner").as_ref(), corner * ppp);
        let t = pane.tint.to_array().map(|v| v as f32 / 255.);
        gl.uniform_4_f32(at("tint").as_ref(), t[0], t[1], t[2], pane.amount);
        gl.uniform_2_f32(at("limits").as_ref(), pane.limits[0], pane.limits[1]);
        gl.uniform_4_f32(at("look").as_ref(), pane.rim, life, ppp, pane.dark as u8 as f32);
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.active_texture(glow::TEXTURE1);
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.active_texture(glow::TEXTURE0);
        self.names = names;
        Ok(())
    }
}
