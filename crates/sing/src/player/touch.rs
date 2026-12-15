//! Controles na tela: desenhados na GPU junto com o jogo, com layout por console. Somem quando um
//! controle físico é usado e voltam ao tocar na tela. Toque fora dos controles, dentro da imagem do
//! jogo, vira ponteiro (tela de baixo do DS). Porte fiel do input_player.c da versão Android.
use sing_gfx::{approach, Gfx, F_BOLD, F_MONO};
use sing_libretro::ffi::joy;

const INK: u32 = 0x07080C;
const WHITE: u32 = 0xF2F3F5;

#[derive(Clone, Copy, PartialEq)]
enum Kind { Dpad, Stick, Btn, Pill, Shoulder, Pause }
#[derive(Clone, Copy, PartialEq)]
enum Shape { Text, Circle, Cross, Square, Triangle, Arrow }

#[derive(Clone)]
struct Ctl { kind: Kind, x: f32, y: f32, w: f32, h: f32, id: i32, axis: i32, axdir: i32, label: &'static str, shape: Shape, down: bool }

struct Face(&'static str, i32, f32, f32, f32, Shape, i32, i32);
const fn f(l: &'static str, id: u32, dx: f32, dy: f32, r: f32) -> Face { Face(l, id as i32, dx, dy, r, Shape::Text, -1, 0) }
const fn fs(id: u32, dx: f32, dy: f32, r: f32, s: Shape) -> Face { Face("", id as i32, dx, dy, r, s, -1, 0) }

static F_DIAMOND_SNES: &[Face] = &[f("X", joy::X, 0.0, -46.0, 25.0), f("Y", joy::Y, -46.0, 0.0, 25.0), f("A", joy::A, 46.0, 0.0, 25.0), f("B", joy::B, 0.0, 46.0, 25.0)];
static F_DIAMOND_PS: &[Face] = &[fs(joy::X, 0.0, -46.0, 25.0, Shape::Triangle), fs(joy::Y, -46.0, 0.0, 25.0, Shape::Square), fs(joy::A, 46.0, 0.0, 25.0, Shape::Circle), fs(joy::B, 0.0, 46.0, 25.0, Shape::Cross)];
static F_TWO: &[Face] = &[f("B", joy::B, -32.0, 20.0, 30.0), f("A", joy::A, 34.0, -20.0, 30.0)];
static F_TWO_SMS: &[Face] = &[f("1", joy::B, -32.0, 20.0, 30.0), f("2", joy::A, 34.0, -20.0, 30.0)];
static F_TWO_PCE: &[Face] = &[f("II", joy::B, -32.0, 20.0, 30.0), f("I", joy::A, 34.0, -20.0, 30.0)];
static F_MD: &[Face] = &[f("A", joy::Y, -58.0, 18.0, 26.0), f("B", joy::B, 0.0, 0.0, 26.0), f("C", joy::A, 58.0, -18.0, 26.0)];
static F_SIX: &[Face] = &[f("X", joy::X, -56.0, -30.0, 23.0), f("Y", joy::L, 0.0, -44.0, 23.0), f("Z", joy::R, 56.0, -58.0, 23.0), f("A", joy::Y, -56.0, 28.0, 23.0), f("B", joy::B, 0.0, 14.0, 23.0), f("C", joy::A, 56.0, 0.0, 23.0)];
static F_ONE: &[Face] = &[f("FOGO", joy::B, 0.0, 0.0, 38.0)];
static F_ARCADE: &[Face] = &[f("3", joy::Y, -30.0, -28.0, 26.0), f("4", joy::X, 30.0, -28.0, 26.0), f("1", joy::B, -30.0, 28.0, 26.0), f("2", joy::A, 30.0, 28.0, 26.0)];
static F_N64: &[Face] = &[f("A", joy::B, -18.0, 34.0, 30.0), f("B", joy::Y, -70.0, -2.0, 24.0),
    Face("", -1, 50.0, -70.0, 15.0, Shape::Arrow, 3, -1), Face("", -1, 50.0, -18.0, 15.0, Shape::Arrow, 3, 1),
    Face("", -1, 24.0, -44.0, 15.0, Shape::Arrow, 2, -1), Face("", -1, 76.0, -44.0, 15.0, Shape::Arrow, 2, 1)];

struct Layout { sys: &'static str, face: &'static [Face], stick: bool, sh: [Option<&'static str>; 4], sel: Option<&'static str>, start: &'static str }
const N: Option<&str> = None;
static LAYOUTS: &[Layout] = &[
    Layout { sys: "nes", face: F_TWO, stick: false, sh: [N; 4], sel: Some("SELECT"), start: "START" },
    Layout { sys: "snes", face: F_DIAMOND_SNES, stick: false, sh: [Some("L"), Some("R"), N, N], sel: Some("SELECT"), start: "START" },
    Layout { sys: "md", face: F_MD, stick: false, sh: [N; 4], sel: Some("MODE"), start: "START" },
    Layout { sys: "sms", face: F_TWO_SMS, stick: false, sh: [N; 4], sel: None, start: "PAUSE" },
    Layout { sys: "gg", face: F_TWO_SMS, stick: false, sh: [N; 4], sel: None, start: "START" },
    Layout { sys: "gb", face: F_TWO, stick: false, sh: [N; 4], sel: Some("SELECT"), start: "START" },
    Layout { sys: "gbc", face: F_TWO, stick: false, sh: [N; 4], sel: Some("SELECT"), start: "START" },
    Layout { sys: "gba", face: F_TWO, stick: false, sh: [Some("L"), Some("R"), N, N], sel: Some("SELECT"), start: "START" },
    Layout { sys: "n64", face: F_N64, stick: true, sh: [Some("L"), Some("R"), Some("Z"), N], sel: None, start: "START" },
    Layout { sys: "nds", face: F_DIAMOND_SNES, stick: false, sh: [Some("L"), Some("R"), N, N], sel: Some("SELECT"), start: "START" },
    Layout { sys: "ps1", face: F_DIAMOND_PS, stick: false, sh: [Some("L1"), Some("R1"), Some("L2"), Some("R2")], sel: Some("SELECT"), start: "START" },
    Layout { sys: "psp", face: F_DIAMOND_PS, stick: false, sh: [Some("L"), Some("R"), N, N], sel: Some("SELECT"), start: "START" },
    Layout { sys: "saturn", face: F_SIX, stick: false, sh: [N, N, Some("L"), Some("R")], sel: None, start: "START" },
    Layout { sys: "dc", face: F_DIAMOND_SNES, stick: true, sh: [N, N, Some("L"), Some("R")], sel: None, start: "START" },
    Layout { sys: "pce", face: F_TWO_PCE, stick: false, sh: [N; 4], sel: Some("SELECT"), start: "RUN" },
    Layout { sys: "a2600", face: F_ONE, stick: false, sh: [N; 4], sel: Some("SELECT"), start: "RESET" },
    Layout { sys: "arcade", face: F_ARCADE, stick: false, sh: [N; 4], sel: Some("FICHA"), start: "START" },
    Layout { sys: "gc", face: F_DIAMOND_SNES, stick: true, sh: [Some("Z"), N, Some("L"), Some("R")], sel: None, start: "START" },
    Layout { sys: "3ds", face: F_DIAMOND_SNES, stick: true, sh: [Some("L"), Some("R"), N, N], sel: Some("SELECT"), start: "START" },
];

#[derive(Clone, Copy, Default)]
struct Touch { on: bool, id: i32, ctl: i32, x0: f32, y0: f32, x: f32, y: f32, pointer: bool }

const LATCH_FRAMES: u8 = 4;

pub struct TouchPad {
    ctl: Vec<Ctl>,
    lay: (i32, i32, i32),
    u: f32,
    touch: [Touch; 10],
    pub btn: [bool; 16],
    /// toque rápido: o botão fica apertado por alguns quadros do núcleo, mesmo que o dedo já tenha saído
    /// (quando um quadro pesado demora, apertar e soltar chegam juntos e o jogo nunca via o Start)
    pub latch: [u8; 16],
    pub axis: [f32; 4],
    stick_ctl: i32,
    stick_d: (f32, f32),
    pub sys: String,
    pub opacity: i32,
    pub size: i32,
    pub vibrate: bool,
    pub accent: u32,
    pub insets: [f32; 4],
    vis: f32,
    pub pointer: (i32, i32, bool),
    /// algum botão novo apertado neste evento (vibrar)
    pub buzz: bool,
}

fn hit(c: &Ctl, x: f32, y: f32, slack: f32) -> bool {
    match c.kind {
        Kind::Dpad | Kind::Stick | Kind::Btn | Kind::Pause => { let (dx, dy, r) = (x - c.x, y - c.y, c.w * slack); dx * dx + dy * dy <= r * r }
        _ => { let e = (slack - 1.0) * c.h; x >= c.x - e && y >= c.y - e && x <= c.x + c.w + e && y <= c.y + c.h + e }
    }
}

pub enum TouchResult { None, OpenMenu }

impl TouchPad {
    pub fn new(sys: &str, opacity: i32, size: i32, vibrate: bool, accent: u32) -> TouchPad {
        TouchPad { ctl: Vec::new(), lay: (0, 0, 0), u: 1.0, touch: [Touch::default(); 10], btn: [false; 16], latch: [0; 16], axis: [0.0; 4], stick_ctl: -1,
            stick_d: (0.0, 0.0), sys: sys.into(), opacity, size, vibrate, accent, insets: [0.0; 4], vis: 1.0, pointer: (0, 0, false), buzz: false }
    }

    fn layout(&self) -> &'static Layout { LAYOUTS.iter().find(|l| l.sys == self.sys).unwrap_or(&LAYOUTS[1]) }

    #[allow(clippy::too_many_arguments)] // posição e tamanho do botão soltos, como no Gfx
    fn add(&mut self, kind: Kind, x: f32, y: f32, w: f32, h: f32, id: i32, label: &'static str) -> &mut Ctl {
        self.ctl.push(Ctl { kind, x, y, w, h, id, axis: -1, axdir: 0, label, shape: Shape::Text, down: false });
        self.ctl.last_mut().unwrap()
    }

    fn build(&mut self, w: i32, h: i32) {
        let size = if self.size > 0 { self.size } else { 100 };
        if (w, h, size) == self.lay && !self.ctl.is_empty() { return; }
        self.lay = (w, h, size);
        self.ctl.clear();
        self.stick_ctl = -1;
        let (wf, hf) = (w as f32, h as f32);
        let mut u = hf / 400.0;
        if wf / u < 640.0 { u = wf / 640.0; }
        self.u = u;
        // 100% ficou pequeno no celular: a base cresceu; o teto impede um lado de invadir o outro
        let s = (u * size as f32 / 100.0 * 1.15).min((wf - self.insets[0] - self.insets[2] - 60.0 * u) / 330.0).min((hf - self.insets[1] - self.insets[3] - 60.0 * u) / 210.0);
        let [il, it, ir, ib] = self.insets;
        let l = self.layout();
        let m = 18.0 * u;
        let r = 58.0 * s;
        let (lx, ly) = (il + m + r, hf - m - r - 8.0 * u);
        if l.stick { self.add(Kind::Stick, lx, ly, r + 4.0 * s, 0.0, -1, ""); self.stick_ctl = self.ctl.len() as i32 - 1; }
        else { self.add(Kind::Dpad, lx, ly, r, 0.0, -1, ""); }
        // a borda direita do botão mais à direita fica dentro da tela, em qualquer tamanho
        let ext = l.face.iter().map(|fc| fc.2 + fc.4).fold(76.0f32, f32::max);
        let (rx, ry) = (wf - ir - m - ext * s, ly);
        for fc in l.face {
            let c = self.add(Kind::Btn, rx + fc.2 * s, ry + fc.3 * s, fc.4 * s, 0.0, fc.1, fc.0);
            c.shape = fc.5;
            c.axis = fc.6;
            c.axdir = fc.7;
        }
        let (sw, sh, top) = (92.0 * s, 38.0 * s, it + m);
        let ids = [joy::L, joy::R, joy::L2, joy::R2];
        let mut row = 0.0;
        for k in [0usize, 2] {
            let mut any = false;
            if let Some(lb) = l.sh[k] { self.add(Kind::Shoulder, il + m, top + row, sw, sh, ids[k] as i32, lb); any = true; }
            if let Some(lb) = l.sh[k + 1] { self.add(Kind::Shoulder, wf - ir - m - sw, top + row, sw, sh, ids[k + 1] as i32, lb); any = true; }
            if any { row += sh + 12.0 * s; }
        }
        let (pw, ph) = (84.0 * s, 32.0 * s);
        let py = hf - ib - 12.0 * u - ph;
        if let Some(sel) = l.sel { self.add(Kind::Pill, wf / 2.0 - pw - 10.0 * s, py, pw, ph, joy::SELECT as i32, sel); }
        self.add(Kind::Pill, if l.sel.is_some() { wf / 2.0 + 10.0 * s } else { wf / 2.0 - pw / 2.0 }, py, pw, ph, joy::START as i32, l.start);
        self.add(Kind::Pause, wf / 2.0, it + 20.0 * u, 15.0 * u, 0.0, -1, "");
    }

    /// Recalcula os botões apertados a partir de todos os dedos.
    fn recompute(&mut self) {
        let before = self.btn;
        self.btn = [false; 16];
        self.axis = [0.0; 4];
        for c in self.ctl.iter_mut() { c.down = false; }
        self.stick_d = (0.0, 0.0);
        for k in 0..self.touch.len() {
            let t = self.touch[k];
            if !t.on || t.pointer || t.ctl < 0 { continue; }
            let ci = t.ctl as usize;
            let c = self.ctl[ci].clone();
            match c.kind {
                Kind::Dpad => {
                    self.ctl[ci].down = true;
                    let (dx, dy) = (t.x - c.x, t.y - c.y);
                    if (dx * dx + dy * dy).sqrt() < c.w * 0.22 { continue; } // zona morta
                    let oct = ((dy.atan2(dx) / (std::f32::consts::PI / 4.0)).round() as i32) & 7;
                    const D: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
                    let (ex, ey) = D[oct as usize];
                    if ex > 0 { self.btn[joy::RIGHT as usize] = true; }
                    if ex < 0 { self.btn[joy::LEFT as usize] = true; }
                    if ey > 0 { self.btn[joy::DOWN as usize] = true; }
                    if ey < 0 { self.btn[joy::UP as usize] = true; }
                }
                Kind::Stick => {
                    let r = c.w * 0.62;
                    let (mut dx, mut dy) = ((t.x - t.x0) / r, (t.y - t.y0) / r);
                    let d = (dx * dx + dy * dy).sqrt();
                    if d > 1.0 { dx /= d; dy /= d; }
                    self.axis[0] = dx;
                    self.axis[1] = dy;
                    self.stick_d = (dx, dy);
                    self.ctl[ci].down = true;
                }
                Kind::Btn => {
                    // dedo entre dois botões aperta os dois (Y+B no SNES, por exemplo)
                    let mut got = 0;
                    for b in self.ctl.iter_mut() { if b.kind == Kind::Btn && hit(b, t.x, t.y, 1.08) { b.down = true; got += 1; } }
                    if got == 0 {
                        // escorregou para fora: segue o mais próximo, se estiver perto
                        let mut best = None;
                        let mut bd = f32::MAX;
                        for (i, b) in self.ctl.iter().enumerate() {
                            if b.kind != Kind::Btn { continue; }
                            let d = (t.x - b.x).powi(2) + (t.y - b.y).powi(2);
                            if d < bd { bd = d; best = Some(i); }
                        }
                        if let Some(i) = best { if bd.sqrt() < self.ctl[i].w * 1.7 { self.ctl[i].down = true; } }
                    }
                }
                Kind::Pill | Kind::Shoulder => { self.ctl[ci].down = hit(&c, t.x, t.y, 1.6); }
                Kind::Pause => {}
            }
        }
        for c in &self.ctl {
            if !c.down || matches!(c.kind, Kind::Dpad | Kind::Stick | Kind::Pause) { continue; }
            if (0..16).contains(&c.id) { self.btn[c.id as usize] = true; }
            if c.axis >= 0 { self.axis[c.axis as usize] = c.axdir as f32; }
        }
        self.buzz = (0..16).any(|i| self.btn[i] && !before[i]);
        for ((latch, &agora), &antes) in self.latch.iter_mut().zip(&self.btn).zip(&before) { if agora && !antes { *latch = LATCH_FRAMES; } }
    }

    fn slot(&self, id: i32, create: bool) -> Option<usize> {
        if let Some(k) = self.touch.iter().position(|t| t.on && t.id == id) { return Some(k); }
        if create { self.touch.iter().position(|t| !t.on) } else { None }
    }

    fn pointer_from(&mut self, x: f32, y: f32, down: bool, out: (i32, i32, i32, i32)) {
        let (ox, oy, w, h) = out;
        if w <= 0 || h <= 0 { return; }
        let fx = ((x - ox as f32) / w as f32).clamp(0.0, 1.0);
        let fy = ((y - oy as f32) / h as f32).clamp(0.0, 1.0);
        self.pointer = ((fx * 65534.0) as i32 - 0x7fff, (fy * 65534.0) as i32 - 0x7fff, down);
    }

    pub fn down(&mut self, id: i32, x: f32, y: f32, w: i32, h: i32, out: (i32, i32, i32, i32)) -> TouchResult {
        self.build(w, h);
        let Some(k) = self.slot(id, true) else { return TouchResult::None };
        self.touch[k] = Touch { on: true, id, ctl: -1, x0: x, y0: y, x, y, pointer: false };
        if self.opacity > 0 {
            let mut best = self.ctl.iter().position(|c| c.kind == Kind::Pause && hit(c, x, y, 1.5));
            if best.is_none() {
                best = self.ctl.iter().position(|c| c.kind != Kind::Pause && c.kind != Kind::Stick && hit(c, x, y, if c.kind == Kind::Btn { 1.25 } else { 1.15 }));
            }
            // analógico flutuante: qualquer toque na parte de baixo à esquerda
            if best.is_none() && self.stick_ctl >= 0 && x < w as f32 * 0.33 && y > h as f32 * 0.35 { best = Some(self.stick_ctl as usize); }
            if let Some(b) = best {
                if self.ctl[b].kind == Kind::Pause { self.touch[k].on = false; return TouchResult::OpenMenu; }
                self.touch[k].ctl = b as i32;
            }
        }
        let (ox, oy, ow, oh) = out;
        if self.touch[k].ctl < 0 && x >= ox as f32 && y >= oy as f32 && x < (ox + ow) as f32 && y < (oy + oh) as f32 {
            self.touch[k].pointer = true;
            self.pointer_from(x, y, true, out);
        }
        self.recompute();
        TouchResult::None
    }

    pub fn moved(&mut self, id: i32, x: f32, y: f32, out: (i32, i32, i32, i32)) {
        let Some(k) = self.slot(id, false) else { return };
        self.touch[k].x = x;
        self.touch[k].y = y;
        if self.touch[k].pointer { self.pointer_from(x, y, true, out); } else { self.recompute(); }
    }

    pub fn up(&mut self, id: i32, x: f32, y: f32, out: (i32, i32, i32, i32)) {
        let Some(k) = self.slot(id, false) else { return };
        if self.touch[k].pointer { self.pointer_from(x, y, false, out); }
        self.touch[k].on = false;
        self.recompute();
    }

    /// Um quadro do núcleo passou.
    pub fn tick(&mut self) { for l in self.latch.iter_mut() { *l = l.saturating_sub(1); } }

    pub fn pressed(&self, i: usize) -> bool { self.btn[i] || self.latch[i] > 0 }

    pub fn release_all(&mut self) {
        self.latch = [0; 16];
        for t in self.touch.iter_mut() { t.on = false; }
        self.pointer.2 = false;
        self.recompute();
    }

    pub fn draw(&mut self, g: &mut Gfx, w: i32, h: i32, want: bool, dt: f32) {
        self.vis = approach(self.vis, if want && self.opacity > 0 { 1.0 } else { 0.0 }, dt, 10.0);
        if self.vis < 0.01 { return; }
        self.build(w, h);
        let a = self.vis * self.opacity as f32 / 100.0;
        let (ac, u) = (self.accent, self.u);
        for c in self.ctl.clone() {
            match c.kind {
                Kind::Dpad => {
                    let (r, arm) = (c.w, c.w * 0.36);
                    g.circle(c.x, c.y, r, INK, 0.38 * a);
                    g.ring(c.x, c.y, r, 1.6 * u, WHITE, 0.22 * a);
                    g.rrect(c.x - arm, c.y - r * 0.8, arm * 2.0, r * 1.6, arm * 0.35, WHITE, 0.16 * a);
                    g.rrect(c.x - r * 0.8, c.y - arm, r * 1.6, arm * 2.0, arm * 0.35, WHITE, 0.16 * a);
                    for (id, dx, dy) in [(joy::UP, 0.0, -1.0), (joy::DOWN, 0.0, 1.0), (joy::LEFT, -1.0, 0.0), (joy::RIGHT, 1.0, 0.0)] {
                        let (cx, cy, s) = (c.x + dx * r * 0.55, c.y + dy * r * 0.55, r * 0.13);
                        let on = self.btn[id as usize];
                        if on { g.rrect(cx - arm, cy - arm, arm * 2.0, arm * 2.0, arm * 0.35, ac, 0.9 * a); }
                        let col = if on { INK } else { WHITE };
                        g.tri(cx + dx * s, cy + dy * s, cx - dx * s * 0.6 - dy * s, cy - dy * s * 0.6 - dx * s, cx - dx * s * 0.6 + dy * s, cy - dy * s * 0.6 + dx * s, col, 0.8 * a);
                    }
                }
                Kind::Stick => {
                    let r = c.w;
                    g.circle(c.x, c.y, r, INK, 0.38 * a);
                    g.ring(c.x, c.y, r, 1.6 * u, WHITE, 0.22 * a);
                    let (kx, ky) = (c.x + self.stick_d.0 * r * 0.55, c.y + self.stick_d.1 * r * 0.55);
                    g.circle(kx, ky, r * 0.42, if c.down { ac } else { WHITE }, if c.down { 0.85 } else { 0.28 } * a);
                }
                Kind::Btn => {
                    g.circle(c.x, c.y, c.w, if c.down { ac } else { INK }, if c.down { 0.9 } else { 0.42 } * a);
                    g.ring(c.x, c.y, c.w, 1.6 * u, if c.down { ac } else { WHITE }, if c.down { 1.0 } else { 0.3 } * a);
                    glyph_shape(g, &c, if c.down { 1.0 } else { 0.85 } * a, if c.down { INK } else { WHITE });
                }
                Kind::Shoulder | Kind::Pill => {
                    let slant = c.h * if c.kind == Kind::Shoulder { 0.35 } else { 0.3 };
                    g.para(c.x, c.y, c.w, c.h, slant, if c.down { ac } else { INK }, if c.down { 0.9 } else { 0.42 } * a);
                    g.para_stroke(c.x, c.y, c.w, c.h, slant, 1.4 * u, if c.down { ac } else { WHITE }, if c.down { 1.0 } else { 0.28 } * a);
                    let fsz = c.h * if c.kind == Kind::Shoulder { 0.52 } else { 0.46 };
                    let font = if c.kind == Kind::Shoulder { F_BOLD } else { F_MONO };
                    let sp = if c.kind == Kind::Pill { fsz * 0.08 } else { 0.0 };
                    let tw = g.text_w(font, fsz, c.label, sp);
                    g.text(font, fsz, c.x + (c.w - tw) / 2.0, c.y + c.h / 2.0 + fsz * 0.36, if c.down { INK } else { WHITE }, 0.9 * a, c.label, sp);
                }
                Kind::Pause => {
                    let r = c.w;
                    g.circle(c.x, c.y, r, INK, 0.45 * a);
                    g.ring(c.x, c.y, r, 1.4 * u, WHITE, 0.25 * a);
                    let (bw, bh) = (r * 0.2, r * 0.8);
                    g.rect(c.x - bw * 1.6, c.y - bh / 2.0, bw, bh, WHITE, 0.85 * a);
                    g.rect(c.x + bw * 0.6, c.y - bh / 2.0, bw, bh, WHITE, 0.85 * a);
                }
            }
        }
    }
}

fn glyph_shape(g: &mut Gfx, c: &Ctl, a: f32, col: u32) {
    let (r, th, x, y) = (c.w * 0.42, (c.w * 0.09).max(2.0), c.x, c.y);
    match c.shape {
        Shape::Circle => g.ring(x, y, r * 0.95, th, col, a),
        Shape::Square => g.stroke_rect(x - r * 0.78, y - r * 0.78, r * 1.56, r * 1.56, th, col, a),
        Shape::Cross => {
            let (d, h) = (r * 0.72, th * 0.5);
            g.quad(x - d - h, y - d + h, x - d + h, y - d - h, x + d + h, y + d - h, x + d - h, y + d + h, col, a);
            g.quad(x + d - h, y - d - h, x + d + h, y - d + h, x - d + h, y + d + h, x - d - h, y + d - h, col, a);
        }
        Shape::Triangle => {
            let px = [x, x + r * 0.9, x - r * 0.9];
            let py = [y - r * 0.85, y + r * 0.6, y + r * 0.6];
            for i in 0..3 {
                let j = (i + 1) % 3;
                let (dx, dy) = (px[j] - px[i], py[j] - py[i]);
                let l = (dx * dx + dy * dy).sqrt();
                let (nx, ny) = (-dy / l * th * 0.5, dx / l * th * 0.5);
                g.quad(px[i] + nx, py[i] + ny, px[j] + nx, py[j] + ny, px[j] - nx, py[j] - ny, px[i] - nx, py[i] - ny, col, a);
            }
        }
        Shape::Arrow => {
            let (k, d) = (r * 0.8, c.axdir as f32);
            if c.axis == 2 { g.tri(x + d * k, y, x - d * k * 0.6, y - k * 0.8, x - d * k * 0.6, y + k * 0.8, col, a); }
            else { g.tri(x, y + d * k, x - k * 0.8, y - d * k * 0.6, x + k * 0.8, y - d * k * 0.6, col, a); }
        }
        Shape::Text => {
            let fsz = c.w * if c.label.chars().count() > 2 { 0.52 } else { 0.9 };
            let tw = g.text_w(F_BOLD, fsz, c.label, 0.0);
            g.text(F_BOLD, fsz, x - tw / 2.0, y + fsz * 0.36, col, a, c.label, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toque_rapido_chega_ao_nucleo() {
        let mut t = TouchPad::new("n64", 70, 100, false, 0);
        t.build(2756, 1268);
        let st = t.ctl.iter().find(|c| c.id == joy::START as i32).map(|c| (c.x + c.w / 2.0, c.y + c.h / 2.0)).unwrap();
        let out = (0, 0, 2756, 1268);
        t.down(1, st.0, st.1, 2756, 1268, out);
        t.up(1, st.0, st.1, out); // apertou e soltou antes do próximo quadro
        assert!(!t.btn[joy::START as usize]);
        for _ in 0..LATCH_FRAMES { assert!(t.pressed(joy::START as usize)); t.tick(); }
        assert!(!t.pressed(joy::START as usize));
    }
    #[test]
    fn tamanho_maximo_nao_cruza() {
        for (w, h, sys) in LAYOUTS.iter().flat_map(|l| [(2756, 1268, l.sys), (1280, 720, l.sys), (800, 480, l.sys)]) {
            let mut t = TouchPad::new(sys, 70, 160, false, 0);
            t.build(w, h);
            let left = t.ctl.iter().filter(|c| matches!(c.kind, Kind::Stick | Kind::Dpad)).map(|c| c.x + c.w).fold(0.0, f32::max);
            let right = t.ctl.iter().filter(|c| c.kind == Kind::Btn).map(|c| c.x - c.w).fold(f32::MAX, f32::min);
            assert!(left < right, "{sys} {w}x{h}: {left} >= {right}");
            let edge = t.ctl.iter().filter(|c| c.kind == Kind::Btn).map(|c| c.x + c.w).fold(0.0, f32::max);
            assert!(edge <= w as f32, "{sys} {w}x{h}: botão sai da tela ({edge})");
            // ombros (L/Z/R) não descem sobre o analógico nem sobre os botões C
            let mid = w as f32 / 2.0;
            for left_side in [true, false] {
                let side = |c: &&Ctl| (c.x < mid) == left_side;
                let sh_bottom = t.ctl.iter().filter(|c| c.kind == Kind::Shoulder).filter(side).map(|c| c.y + c.h).fold(0.0, f32::max);
                let top = t.ctl.iter().filter(|c| matches!(c.kind, Kind::Stick | Kind::Dpad | Kind::Btn)).filter(side).map(|c| c.y - c.w).fold(f32::MAX, f32::min);
                assert!(sh_bottom < top, "{sys} {w}x{h} esquerda={left_side}: ombros {sh_bottom} >= {top}");
            }
        }
    }
}
