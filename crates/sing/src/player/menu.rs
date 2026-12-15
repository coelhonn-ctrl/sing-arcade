//! Menu de pausa e avisos, desenhados na GPU no mesmo lote do jogo.
//! Visual da central: fundo #07080C, Anton nos títulos, Space Grotesk no texto, JetBrains Mono nos
//! rótulos, recortes diagonais e a cor do console. Entra deslizando e esmaecendo; o destaque corre até
//! o item. Sem quique. Funciona com toque (tocar no item, arrastar a lista), controle e teclado.
use crate::plat::{Btn, Ev, Key, AX_LX, AX_LY};
use sing_gfx::{ease_out, Gfx, F_BOLD, F_MONO, F_TEXT, F_TITLE};
use sing_libretro::options::CoreOpt;

const BG: u32 = 0x07080C;
const TEXT: u32 = 0xF2F3F5;
const MUTED: u32 = 0x8D94A1;
const SOFT: u32 = 0xA9B0BC;
const LINE: u32 = 0x232833;
pub const SLOTS: i32 = 10;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Item { Resume, Save, Load, Options, Disc, AutoSave, TouchSize, Reset, Quit }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Page { Main, Options, Disc, Continue }

pub enum Action { None, Close, Save(i32), Load(i32), Reset, Quit, Disc(u32), Cycle(usize, i32), SaveOptions, TouchSize(i32), AutoSave, ContinueAuto }

/// O que o menu precisa saber do jogo para desenhar.
pub struct Ctx<'a> {
    pub opts: &'a [CoreOpt],
    pub disc_count: u32,
    pub disc_index: u32,
    pub disc_labels: Vec<String>,
    pub slot_exists: [bool; SLOTS as usize],
    pub session_s: f64,
}

#[derive(Clone, Copy)]
struct Row { y0: f32, y1: f32, index: usize, al: f32, ar: f32 }

pub struct Menu {
    pub open: bool,
    closing: bool,
    t_open: f64,
    page: Page,
    sel: usize,
    scroll: usize,
    sel_y: f64,
    pub slot: i32,
    toast: String,
    toast_until: f64,
    toast_len: f64,
    pub accent: u32,
    pub title: String,
    pub console: String,
    pub core_name: String,
    items: Vec<Item>,
    last_t: f64,
    held_dir: i32,
    held_rep: f64,
    axis_last: [i32; 2],
    rows: Vec<Row>,
    max_rows_last: usize,
    panel_right: f32,
    back_box: (f32, f32, f32, f32),
    drag: Option<(i32, f32, f32, f32, bool, f32)>, // id, x0, y0, y, dragged, acc
    s: f32,
    pub insets: [f32; 4],
    /// tamanho dos botões da tela (só em aparelho de toque); None esconde o item
    pub touch_size: Option<i32>,
    /// salvamento automático deste jogo: None esconde o item (desligado em Configurações)
    pub autosave: Option<bool>,
    /// quando foi o salvamento automático oferecido ao abrir ("HOJE 14:32")
    pub auto_when: String,
    /// espaço ocupado à espera do segundo aperto para ser substituído (espaço, até quando)
    trocar: Option<(i32, f64)>,
}

#[allow(clippy::too_many_arguments)] // desenho: os quatro cantos do trapézio
fn trap(g: &mut Gfx, y0: f32, y1: f32, xl0: f32, xr0: f32, xl1: f32, xr1: f32, rgb: u32, a: f32) {
    g.quad(xl0, y0, xr0, y0, xr1, y1, xl1, y1, rgb, a);
}

fn visible(opts: &[CoreOpt]) -> Vec<usize> { (0..opts.len()).filter(|&i| opts[i].visible && opts[i].vals.len() > 1).collect() }

impl Menu {
    pub fn new(accent: u32, title: &str, console: &str, core_name: &str) -> Menu {
        Menu { open: false, closing: false, t_open: 0.0, page: Page::Main, sel: 0, scroll: 0, sel_y: 0.0, slot: 0, toast: String::new(),
            toast_until: 0.0, toast_len: 2.5, accent, title: title.into(), console: console.into(), core_name: core_name.into(), items: Vec::new(),
            last_t: 0.0, held_dir: 0, held_rep: 0.0, axis_last: [0; 2], rows: Vec::new(), max_rows_last: 3, panel_right: 0.0,
            back_box: (0.0, 0.0, 0.0, 0.0), drag: None, s: 1.0, insets: [0.0; 4], touch_size: None, autosave: None, auto_when: String::new(), trocar: None }
    }

    pub fn is_active(&self, now: f64) -> bool { self.open || (now < self.toast_until && !self.toast.is_empty()) }
    pub fn is_open_for_input(&self) -> bool { self.open && !self.closing }

    pub fn show(&mut self, now: f64, ctx: &Ctx) {
        if self.open && !self.closing { return; }
        self.open = true;
        self.closing = false;
        self.t_open = now;
        self.page = Page::Main;
        self.sel = 0;
        self.scroll = 0;
        self.sel_y = 0.0;
        self.items = vec![Item::Resume, Item::Save, Item::Load];
        if !visible(ctx.opts).is_empty() { self.items.push(Item::Options); }
        if ctx.disc_count > 1 { self.items.push(Item::Disc); }
        if self.autosave.is_some() { self.items.push(Item::AutoSave); }
        if self.touch_size.is_some() { self.items.push(Item::TouchSize); }
        self.items.push(Item::Reset);
        self.items.push(Item::Quit);
    }

    /// Ao abrir um jogo que tem salvamento automático: continuar dele ou abrir normalmente.
    pub fn show_continue(&mut self, now: f64, when: &str) {
        self.open = true;
        self.closing = false;
        self.t_open = now;
        self.page = Page::Continue;
        self.sel = 0;
        self.scroll = 0;
        self.sel_y = 0.0;
        self.auto_when = when.into();
    }

    pub fn close(&mut self, now: f64) {
        if !self.open || self.closing { return; }
        self.closing = true;
        self.t_open = now;
        self.drag = None;
    }

    pub fn toast(&mut self, msg: &str, secs: f64, now: f64) {
        self.toast = msg.into();
        self.toast_until = now + secs;
        self.toast_len = secs;
    }

    fn go(&mut self, p: Page) { self.page = p; self.sel = 0; self.scroll = 0; }

    fn count(&self, ctx: &Ctx) -> usize {
        match self.page { Page::Main => self.items.len(), Page::Disc => ctx.disc_count as usize, Page::Options => visible(ctx.opts).len(), Page::Continue => 2 }
    }

    fn activate(&mut self, ctx: &Ctx, now: f64) -> Action {
        match self.page {
            Page::Main => match self.items[self.sel] {
                Item::Resume => { self.close(now); Action::Close }
                Item::Save => {
                    // espaço com estado: um aperto só não apaga o que estava lá
                    let ok = self.trocar.take().is_some_and(|(s, ate)| s == self.slot && now < ate);
                    if ctx.slot_exists[self.slot as usize] && !ok {
                        self.trocar = Some((self.slot, now + 3.0));
                        self.toast(&format!("O espaço {} já tem um estado. Aperte de novo para substituir", self.slot + 1), 3.0, now);
                        return Action::None;
                    }
                    Action::Save(self.slot)
                }
                Item::Load => {
                    if !ctx.slot_exists[self.slot as usize] { self.toast("Esse espaço está vazio", 2.0, now); return Action::None; }
                    Action::Load(self.slot)
                }
                Item::Options => { self.go(Page::Options); Action::None }
                Item::Disc => { self.go(Page::Disc); self.sel = ctx.disc_index as usize; Action::None }
                Item::TouchSize => Action::TouchSize(0),
                Item::AutoSave => Action::AutoSave,
                Item::Reset => { self.close(now); Action::Reset }
                Item::Quit => Action::Quit,
            },
            Page::Disc => { let i = self.sel as u32; self.go(Page::Main); Action::Disc(i) }
            Page::Continue => { self.close(now); if self.sel == 0 { Action::ContinueAuto } else { Action::Close } }
            Page::Options => { let v = visible(ctx.opts); if v.is_empty() { Action::None } else { Action::Cycle(v[self.sel], 1) } }
        }
    }

    fn back(&mut self, now: f64) -> Action {
        match self.page {
            Page::Main | Page::Continue => { self.close(now); Action::Close }
            p => {
                let target = if p == Page::Options { Item::Options } else { Item::Disc };
                self.go(Page::Main);
                if let Some(i) = self.items.iter().position(|&x| x == target) { self.sel = i; }
                if p == Page::Options { Action::SaveOptions } else { Action::None }
            }
        }
    }

    fn mv(&mut self, dir: i32, ctx: &Ctx) -> Action {
        let n = self.count(ctx);
        if n == 0 { return Action::None; }
        if dir == -1 || dir == 1 { self.sel = ((self.sel as i32 + dir).rem_euclid(n as i32)) as usize; return Action::None; }
        let d = dir.signum();
        if self.page == Page::Main && matches!(self.items[self.sel], Item::Save | Item::Load) {
            self.slot = (self.slot + d).rem_euclid(SLOTS);
        } else if self.page == Page::Main && self.items[self.sel] == Item::AutoSave {
            return Action::AutoSave;
        } else if self.page == Page::Main && self.items[self.sel] == Item::TouchSize {
            return Action::TouchSize(d);
        } else if self.page == Page::Options {
            let v = visible(ctx.opts);
            if !v.is_empty() { return Action::Cycle(v[self.sel], d); }
        }
        Action::None
    }

    fn press_dir(&mut self, dir: i32, ctx: &Ctx, now: f64) -> Action { self.held_dir = dir; self.held_rep = now + 0.38; self.mv(dir, ctx) }

    /// Repetição ao segurar a direção.
    pub fn tick(&mut self, ctx: &Ctx, now: f64) -> Action {
        if self.held_dir != 0 && self.is_open_for_input() && now >= self.held_rep {
            self.held_rep = now + 0.09;
            return self.mv(self.held_dir, ctx);
        }
        Action::None
    }

    fn tap(&mut self, x: f32, y: f32, ctx: &Ctx, now: f64) -> Action {
        let s = self.s;
        if x > self.panel_right { return self.back(now); }
        let (bx0, bx1, by0, by1) = self.back_box;
        if x >= bx0 && x <= bx1 && y >= by0 && y <= by1 { return self.back(now); }
        for r in self.rows.clone() {
            if y < r.y0 || y > r.y1 { continue; }
            self.sel = r.index;
            if r.ar > 0.0 {
                let mid = (r.al + r.ar) / 2.0;
                if x >= r.al - 40.0 * s && x < mid { return self.mv(-2, ctx); }
                if x >= mid && x <= r.ar + 40.0 * s { return self.mv(2, ctx); }
            }
            return if self.page == Page::Options { self.mv(2, ctx) } else { self.activate(ctx, now) };
        }
        Action::None
    }

    /// Eventos enquanto o menu está aberto (devolve None se não for com ele).
    pub fn event(&mut self, e: &Ev, ctx: &Ctx, now: f64) -> Option<Action> {
        if !self.is_open_for_input() { return None; }
        Some(match e {
            Ev::Back => self.back(now),
            Ev::Key { key, down: true, .. } => match key {
                Key::Up => self.press_dir(-1, ctx, now),
                Key::Down => self.press_dir(1, ctx, now),
                Key::Left => self.press_dir(-2, ctx, now),
                Key::Right => self.press_dir(2, ctx, now),
                Key::Enter | Key::Space | Key::Char('z') => self.activate(ctx, now),
                Key::Escape | Key::Backspace | Key::Char('x') => self.back(now),
                _ => Action::None,
            },
            Ev::Key { down: false, .. } => { self.held_dir = 0; Action::None }
            Ev::PadDown { btn, .. } => match btn {
                Btn::Up => self.press_dir(-1, ctx, now),
                Btn::Down => self.press_dir(1, ctx, now),
                Btn::Left => self.press_dir(-2, ctx, now),
                Btn::Right => self.press_dir(2, ctx, now),
                Btn::A => self.activate(ctx, now),
                Btn::B => self.back(now),
                Btn::Start | Btn::Guide => { self.close(now); Action::Close }
                Btn::L1 if self.page == Page::Main => { self.slot = (self.slot - 1).rem_euclid(SLOTS); Action::None }
                Btn::R1 if self.page == Page::Main => { self.slot = (self.slot + 1).rem_euclid(SLOTS); Action::None }
                _ => Action::None,
            },
            Ev::PadUp { .. } => { self.held_dir = 0; Action::None }
            Ev::PadAxis { axis, value, .. } if *axis == AX_LX || *axis == AX_LY => {
                let k = (*axis == AX_LY) as usize;
                let dir = if *value < -0.6 { -1 } else if *value > 0.6 { 1 } else { 0 };
                if dir != self.axis_last[k] {
                    self.axis_last[k] = dir;
                    if dir != 0 { return Some(self.press_dir(if k == 1 { dir } else { dir * 2 }, ctx, now)); }
                    self.held_dir = 0;
                }
                Action::None
            }
            Ev::Scroll { dy, .. } => self.mv(if *dy > 0.0 { -1 } else { 1 }, ctx),
            Ev::TouchDown { id, x, y } => { if self.drag.is_none() { self.drag = Some((*id, *x, *y, *y, false, 0.0)); } Action::None }
            Ev::TouchMove { id, y, .. } => {
                let n = self.count(ctx);
                let (s, maxr) = (self.s, self.max_rows_last);
                if let Some(d) = self.drag.as_mut() {
                    if d.0 != *id { return Some(Action::None); }
                    if (y - d.2).abs() > 14.0 * s { d.4 = true; }
                    if d.4 {
                        // arrastar a lista: cada altura de linha move uma posição
                        let rh = 76.0 * s;
                        d.5 += d.3 - y;
                        d.3 = *y;
                        while d.5 > rh { d.5 -= rh; if self.scroll + maxr < n { self.scroll += 1; if self.sel < self.scroll { self.sel = self.scroll; } } }
                        while d.5 < -rh { d.5 += rh; if self.scroll > 0 { self.scroll -= 1; if self.sel >= self.scroll + maxr { self.sel = self.scroll + maxr - 1; } } }
                    }
                }
                Action::None
            }
            Ev::TouchUp { id, .. } => {
                match self.drag.take() {
                    Some(d) if d.0 == *id && !d.4 => self.tap(d.1, d.2, ctx, now),
                    Some(d) if d.0 != *id => { self.drag = Some(d); Action::None }
                    _ => Action::None,
                }
            }
            _ => Action::None,
        })
    }

    fn chip(&self, g: &mut Gfx, x: f32, y: f32, key: &str, label: &str, a: f32) -> f32 {
        let s = self.s;
        let (h, fs) = (34.0 * s, 16.0 * s);
        let kw = g.text_w(F_MONO, fs, key, 0.0) + 24.0 * s;
        trap(g, y, y + h, x + 7.0 * s, x + kw, x, x + kw - 7.0 * s, LINE, a);
        g.text(F_MONO, fs, x + 12.0 * s, y + h / 2.0 + fs * 0.36, TEXT, a, key, 0.0);
        let lw = g.text(F_MONO, fs, x + kw + 10.0 * s, y + h / 2.0 + fs * 0.36, MUTED, a, label, 2.0 * s);
        kw + 10.0 * s + lw
    }

    pub fn draw(&mut self, g: &mut Gfx, cw: f32, ch: f32, ctx: &Ctx, now: f64) {
        self.s = (ch / 1080.0).min(cw / 1920.0).max(0.45) * if cw < 1400.0 { 1.25 } else { 1.0 };
        if self.open { self.draw_menu(g, cw, ch, ctx, now); }
        self.draw_toast(g, cw, now);
        self.last_t = now;
    }

    fn draw_menu(&mut self, g: &mut Gfx, cw: f32, ch: f32, ctx: &Ctx, t: f64) {
        let s = self.s;
        let since = t - self.t_open;
        let k = if self.closing { 1.0 - ease_out(since / 0.18) } else { ease_out(since / 0.34) };
        if self.closing && since >= 0.18 { self.open = false; self.closing = false; return; }
        let a = k as f32;
        let ac = self.accent;
        let [il, _it, ir, _ib] = self.insets;
        g.rect(0.0, 0.0, cw, ch, BG, 0.55 * a);
        let mut pw = if matches!(self.page, Page::Options | Page::Continue) { 0.64 } else { 0.52 } * cw;
        if pw < 640.0 * s { pw = (640.0 * s).min(cw); }
        let slant = 110.0 * s;
        let off = -(1.0 - k as f32) * 70.0 * s;
        self.panel_right = pw + off;
        trap(g, 0.0, ch, 0.0, pw + off, 0.0, pw - slant + off, BG, 0.97 * a);
        trap(g, 0.0, ch, pw + off, pw + off + 3.0 * s, pw - slant + off, pw - slant + off + 3.0 * s, ac, a);
        trap(g, 0.0, 6.0 * s, 0.0, pw * 0.42 + off, 0.0, pw * 0.42 - 6.0 * s + off, ac, a);
        let pad = (64.0 * s).max(il + 28.0 * s) + off;
        let cons = if self.console.is_empty() { self.core_name.to_uppercase() } else { self.console.to_uppercase() };
        let hy = 64.0 * s;
        g.text(F_MONO, 17.0 * s, pad, hy, ac, a, &format!("{}  ·  {cons}", if self.page == Page::Continue { "SALVAMENTO AUTOMÁTICO" } else { "PAUSADO" }), 3.0 * s);
        let title = match self.page { Page::Options => "Opções do núcleo".to_string(), Page::Disc => "Trocar disco".to_string(), Page::Main | Page::Continue => self.title.clone() }.to_uppercase();
        let maxw = pw - slant - (pad - off) - 40.0 * s;
        let mut tsize = 76.0 * s;
        while tsize > 36.0 * s && g.text_w(F_TITLE, tsize, &title, 0.0) > maxw * 1.9 { tsize -= 4.0 * s; }
        let rise = (1.0 - k as f32) * 18.0 * s;
        g.text_wrap(F_TITLE, tsize, pad, hy + 12.0 * s + tsize + rise, tsize * 1.02, maxw, TEXT, a, &title, 2);
        let list_top = hy + 12.0 * s + tsize + g.text_wrap_h() + 34.0 * s;
        let rh = 76.0 * s;
        let list_bottom = ch - 96.0 * s;
        let max_rows = (((list_bottom - list_top) / rh) as usize).clamp(3, 24);
        self.max_rows_last = max_rows;
        let n = self.count(ctx);
        if self.drag.is_none() {
            if self.sel < self.scroll { self.scroll = self.sel; }
            if self.sel >= self.scroll + max_rows { self.scroll = self.sel + 1 - max_rows; }
        }
        let dt = (t - self.last_t).min(0.1);
        let target = (self.sel as f64 - self.scroll as f64) * rh as f64;
        if since < 0.05 || (self.sel_y - target).abs() > rh as f64 * 6.0 { self.sel_y = target; }
        self.sel_y += (target - self.sel_y) * (1.0 - (-dt * 22.0).exp());
        let list_x1 = pw - slant - 30.0 * s + off;
        let sy = list_top + self.sel_y as f32;
        let edge_at = slant * (sy / ch);
        if self.sel >= self.scroll && self.sel < self.scroll + max_rows {
            trap(g, sy + 6.0 * s, sy + rh - 6.0 * s, pad - 10.0 * s, list_x1 - edge_at + 12.0 * s, pad - 22.0 * s, list_x1 - edge_at, ac, a);
        }
        let vis = visible(ctx.opts);
        self.rows.clear();
        for r in 0..max_rows {
            let i = self.scroll + r;
            if i >= n { break; }
            let y = list_top + r as f32 * rh;
            let sel = i == self.sel;
            let ex = slant * (y / ch);
            let (label, mut value, arrows_on) = match self.page {
                Page::Main => {
                    let it = self.items[i];
                    let label = match it {
                        Item::Resume => "Continuar", Item::Save => "Salvar estado", Item::Load => "Carregar estado", Item::Options => "Opções do núcleo",
                        Item::Disc => "Trocar disco", Item::AutoSave => "Salvamento automático", Item::TouchSize => "Tamanho dos botões", Item::Reset => "Reiniciar jogo", Item::Quit => "Sair para a central",
                    }.to_string();
                    if matches!(it, Item::Save | Item::Load) {
                        let empty = it == Item::Load && !ctx.slot_exists[self.slot as usize];
                        (label, format!("ESPAÇO {}{}", self.slot + 1, if empty { " · VAZIO" } else { "" }), true)
                    } else if it == Item::AutoSave {
                        (label, if self.autosave == Some(true) { "LIGADO".into() } else { "DESLIGADO".into() }, true)
                    } else if it == Item::TouchSize {
                        (label, format!("{}%", self.touch_size.unwrap_or(100)), true)
                    } else { (label, String::new(), false) }
                }
                Page::Disc => {
                    let lab = ctx.disc_labels.get(i).cloned().unwrap_or_default();
                    (format!("Disco {}{}{}", i + 1, if lab.is_empty() { "" } else { " · " }, lab), if ctx.disc_index as usize == i { "NO DRIVE".into() } else { String::new() }, false)
                }
                Page::Continue => {
                    if i == 0 { ("Continuar de onde parou".to_string(), format!("SALVO {}", self.auto_when.to_uppercase()), false) }
                    else { ("Abrir o jogo normalmente".to_string(), String::new(), false) }
                }
                Page::Options => {
                    let o = &ctx.opts[vis[i]];
                    (if o.desc.is_empty() { o.key.clone() } else { o.desc.clone() }, o.label().to_uppercase(), true)
                }
            };
            if value.chars().count() > 26 { value = value.chars().take(24).collect::<String>() + ".."; }
            let row_a = if self.closing { a } else { a * ease_out((since - 0.04 * r as f64) / 0.3) as f32 };
            let x1 = list_x1 - ex;
            let ty = y + rh * 0.5 + 11.0 * s;
            let tc = if sel { BG } else { TEXT };
            let (mut vw, mut vx) = (0.0, x1);
            if !value.is_empty() {
                vw = g.text_w(F_MONO, 18.0 * s, &value, 1.5 * s);
                vx = x1 - vw - if arrows_on { 34.0 * s } else { 0.0 };
            }
            g.text_fit(if sel { F_BOLD } else { F_TEXT }, 30.0 * s, pad, ty, (if value.is_empty() { x1 } else { vx - 24.0 * s }) - pad, tc, row_a, &label, 0.0);
            if !value.is_empty() {
                g.text(F_MONO, 18.0 * s, vx, ty - 3.0 * s, if sel { BG } else { SOFT }, row_a, &value, 1.5 * s);
                if arrows_on && sel {
                    let (cx, cy, gap, z) = (vx + vw / 2.0, ty - 9.0 * s, vw / 2.0 + 18.0 * s, 8.0 * s);
                    g.tri(cx - gap, cy, cx - gap + z, cy - z, cx - gap + z, cy + z, BG, row_a);
                    g.tri(cx + gap, cy, cx + gap - z, cy - z, cx + gap - z, cy + z, BG, row_a);
                }
            }
            self.rows.push(Row { y0: y, y1: y + rh, index: i, al: if arrows_on { vx - 18.0 * s } else { 0.0 }, ar: if arrows_on { vx + vw + 18.0 * s } else { 0.0 } });
        }
        if n > max_rows {
            g.text(F_MONO, 15.0 * s, pad, list_top + max_rows as f32 * rh + 20.0 * s, MUTED, a, &format!("{} / {n}", self.sel + 1), 2.0 * s);
        }
        if self.page == Page::Options && n > 0 {
            let o = &ctx.opts[vis[self.sel]];
            let iw = cw - (pw + off) - 60.0 * s;
            if !o.info.is_empty() && iw > 220.0 * s {
                g.text_wrap(F_TEXT, 19.0 * s, pw + off + 30.0 * s, list_top + 20.0 * s, 27.0 * s, iw - 30.0 * s, SOFT, a, &o.info, 6);
            }
        }
        let (fy, mut fx) = (ch - 58.0 * s, pad);
        fx += if self.page == Page::Options { self.chip(g, fx, fy, "← →", "MUDAR", a) } else { self.chip(g, fx, fy, "A", "CONFIRMAR", a) } + 30.0 * s;
        let bx0 = fx - 10.0 * s;
        fx += self.chip(g, fx, fy, "B", match self.page { Page::Main => "VOLTAR AO JOGO", Page::Continue => "ABRIR NORMALMENTE", Page::Options => "VOLTAR E SALVAR", Page::Disc => "VOLTAR" }, a);
        self.back_box = (bx0, fx + 10.0 * s, fy - 14.0 * s, fy + 48.0 * s);
        let p = ctx.session_s.max(0.0) as i64;
        let info = format!("SESSÃO {:02}:{:02}  ·  {}", p / 60, p % 60, self.core_name.to_uppercase());
        let iw = g.text_w(F_MONO, 15.0 * s, &info, 2.0 * s);
        g.text(F_MONO, 15.0 * s, cw - ir - iw - 40.0 * s, ch - 36.0 * s, SOFT, a, &info, 2.0 * s);
    }

    fn draw_toast(&mut self, g: &mut Gfx, cw: f32, t: f64) {
        let left = self.toast_until - t;
        if left <= 0.0 || self.toast.is_empty() { return; }
        let s = self.s;
        let shown = t - (self.toast_until - self.toast_len);
        let a = (ease_out(shown / 0.25).min((left / 0.3).min(1.0))) as f32;
        if a <= 0.0 { return; }
        let size = 24.0 * s;
        let tw = g.text_w(F_TEXT, size, &self.toast, 0.0);
        let (h, w) = (60.0 * s, tw + 80.0 * s);
        let x = (cw - w) / 2.0;
        let y = self.insets[1] + 120.0 * s - (1.0 - a) * 12.0 * s;
        trap(g, y, y + h, x + 18.0 * s, x + w, x, x + w - 18.0 * s, BG, 0.92 * a);
        trap(g, y, y + h, x + 18.0 * s, x + 24.0 * s, x, x + 6.0 * s, self.accent, a);
        let msg = self.toast.clone();
        g.text(F_TEXT, size, x + 44.0 * s, y + h / 2.0 + 9.0 * s, TEXT, a, &msg, 0.0);
    }
}
