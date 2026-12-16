//! Toque e mouse: arrastar, rolar com inércia e tocar nos alvos.
use super::*;

impl Central {
    fn tap(&mut self, p: &mut Plat, x: f32, y: f32) {
        let inside = |h: &Hit| x >= h.x && y >= h.y && x < h.x + h.w && y < h.y + h.h;
        if self.dlg_core || self.dlg_all > 0 {
            if let Some(h) = self.hits.iter().rev().find(|h| matches!(h.act, A::DlgCancel | A::AllGo | A::AllLater | A::UpdGo | A::AvisoGo) && inside(h)).copied() { self.do_action(p, h.act, 0); }
            else if self.dlg_all == 3 {
                // toque fora dos botões: rola o que mudou (volta ao começo no fim)
                let n = self.net.st.upd_offer.lock().unwrap().as_ref().map(|o| o.novidades.len()).unwrap_or(0);
                self.upd_scroll = if self.upd_scroll + 4 >= n { 0 } else { self.upd_scroll + 4 };
                self.wake(0.3);
            }
            return;
        }
        if self.prof_edit.is_some() {
            match self.hits.iter().rev().find(|h| matches!(h.act, A::ProfRename | A::ProfDelete | A::ProfEditClose) && inside(h)).copied() {
                Some(h) => self.do_action(p, h.act, h.arg),
                None => { self.prof_edit = None; self.wake(0.3); }
            }
            return;
        }
        let found = self.hits.iter().rev().find(|h| inside(h) && !matches!(h.act, A::Drag | A::HeroDrag)).copied();
        if let Some(h) = found {
            if self.touch_ui && self.lib.settings().vibrate { p.vibrate(10); }
            self.do_action(p, h.act, h.arg);
        }
    }

    fn touch_target(&self, x: f32, y: f32) -> Tg {
        if y < self.tb { return Tg::Tabs; }
        match self.screen {
            Sc::Home => {
                let inside = |h: &Hit| x >= h.x && y >= h.y && x < h.x + h.w && y < h.y + h.h;
                for h in self.hits.iter().rev() {
                    if !inside(h) { continue; }
                    match (h.act, h.arg) {
                        (A::Platform, _) | (A::Drag, 1) => return Tg::RowPlat,
                        (A::Drag, a) if a == 10 + Z_RECENT => return Tg::RowRecent,
                        (A::Drag, a) if a == 10 + Z_TOP => return Tg::RowPlayed,
                        (A::HeroDrag, _) => return Tg::Hero,
                        _ => {}
                    }
                }
                Tg::Page
            }
            Sc::Panel => Tg::Panel,
            Sc::Catalog => Tg::Cat,
            Sc::Settings => Tg::Set,
            Sc::Access | Sc::Profiles => Tg::None,
            Sc::Sync => Tg::Sync,
            Sc::Achievements => Tg::Ach,
        }
    }

    pub(super) fn on_touch(&mut self, p: &mut Plat, e: &Ev) {
        let slop = 9.0 * p.density();
        match *e {
            Ev::TouchDown { id, x, y } => {
                if self.tc.down { return; }
                self.pad_mode = false;
                self.tc = Touch { down: true, moved: false, id, x0: x, y0: y, x, y, lx: x, ly: y, lt: self.t, vx: 0.0, vy: 0.0 };
                self.tc_target = self.touch_target(x, y);
                self.home_vel = 0.0;
                self.cat_vel = 0.0;
                self.row_vel = [0.0; Z_COUNT];
                self.wake(0.3);
            }
            Ev::TouchMove { id, x, y } if self.tc.down && id == self.tc.id => {
                let (dx, dy) = (x - self.tc.lx, y - self.tc.ly);
                let dt = self.t - self.tc.lt;
                if dt > 0.001 {
                    self.tc.vx = self.tc.vx * 0.6 + (dx as f64 / dt) as f32 * 0.4;
                    self.tc.vy = self.tc.vy * 0.6 + (dy as f64 / dt) as f32 * 0.4;
                }
                self.tc.lx = x; self.tc.ly = y; self.tc.lt = self.t;
                self.tc.x = x; self.tc.y = y;
                if !self.tc.moved && ((x - self.tc.x0).abs() > slop || (y - self.tc.y0).abs() > slop) {
                    self.tc.moved = true;
                    let horiz = (x - self.tc.x0).abs() > (y - self.tc.y0).abs();
                    if matches!(self.tc_target, Tg::RowPlat | Tg::RowRecent | Tg::RowPlayed | Tg::Hero) && !horiz { self.tc_target = Tg::Page; }
                }
                if !self.tc.moved { return; }
                match self.tc_target {
                    Tg::Page => self.home_scroll -= dy,
                    Tg::RowPlat => self.row_x[Z_PLAT] -= dx,
                    Tg::RowRecent => self.row_x[Z_RECENT] -= dx,
                    Tg::RowPlayed => self.row_x[Z_TOP] -= dx,
                    Tg::Panel => self.panel_x -= dx,
                    Tg::Tabs => self.tabs_scroll -= dx,
                    Tg::Cat => self.cat_scroll -= dy,
                    Tg::Set => self.set_scroll -= dy,
                    Tg::Ach => self.ach_scroll -= dy,
                    Tg::Sync => self.sync_scroll_by(dy),
                    _ => {}
                }
                self.wake(0.3);
            }
            Ev::TouchUp { id, x, .. } if self.tc.down && id == self.tc.id => {
                self.tc.down = false;
                if !self.tc.moved { if x >= 0.0 { let (x0, y0) = (self.tc.x0, self.tc.y0); self.tap(p, x0, y0); } return; }
                if self.t - self.tc.lt > 0.08 { self.tc.vx = 0.0; self.tc.vy = 0.0; }
                let (vx, vy) = (self.tc.vx, self.tc.vy);
                match self.tc_target {
                    Tg::Page => self.home_vel = -vy,
                    Tg::RowPlat => self.row_vel[Z_PLAT] = -vx,
                    Tg::RowRecent => self.row_vel[Z_RECENT] = -vx,
                    Tg::RowPlayed => self.row_vel[Z_TOP] = -vx,
                    Tg::Cat => self.cat_vel = -vy,
                    Tg::Ach => self.ach_vel = -vy,
                    Tg::Hero => if (self.tc.x - self.tc.x0).abs() > 40.0 * self.u { self.hero_go(self.hero_i as i32 + if self.tc.x < self.tc.x0 { 1 } else { -1 }); },
                    Tg::Panel => {
                        let (_, _, step) = self.panel_geom();
                        let proj = self.panel_x - vx * 0.18;
                        let n = self.order_sys.len();
                        if n > 0 {
                            let ns = ((proj / step).round().max(0.0) as usize).min(n - 1);
                            if ns != self.panel_sel { self.panel_sel = ns; self.panel_sel_t = self.t; }
                        }
                    }
                    _ => {}
                }
                self.wake(1.0);
            }
            _ => {}
        }
    }

    /// Roda do mouse (PC): rola a página, as fileiras com Shift ou a fileira do painel.
    pub(super) fn on_scroll(&mut self, dx: f32, dy: f32) {
        self.pad_mode = false;
        let d = if dy.abs() >= dx.abs() { dy } else { dx };
        match self.screen {
            Sc::Home => self.home_vel = 0.0 + (-d * 9.0),
            Sc::Catalog => self.cat_vel = -d * 9.0,
            Sc::Settings => self.set_scroll -= d,
            Sc::Achievements => self.ach_vel = -d * 9.0,
            Sc::Panel => {
                let n = self.order_sys.len();
                if n > 0 {
                    let ns = (self.panel_sel as i32 + if d < 0.0 { 1 } else { -1 }).clamp(0, n as i32 - 1) as usize;
                    if ns != self.panel_sel { self.panel_sel = ns; self.panel_sel_t = self.t; }
                }
            }
            Sc::Sync => self.sync_scroll_by(d),
            Sc::Access | Sc::Profiles => {}
        }
        self.wake(0.6);
    }
}
