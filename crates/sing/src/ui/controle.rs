//! Controle e teclado: direcional e botões em cada tela.
use super::*;

impl Central {
    fn pad_dir(&mut self, dx: i32, dy: i32) {
        self.pad_mode = true;
        self.wake(0.5);
        let u = self.u;
        match self.screen {
            Sc::Home => {
                if dy != 0 {
                    let mut z = self.zone as i32;
                    loop {
                        z += dy;
                        let empty = (z == Z_PLAT as i32 && self.plat_list.is_empty()) || (z == Z_RECENT as i32 && self.recent.is_empty()) || (z == Z_TOP as i32 && self.played.is_empty());
                        if !(z >= 0 && z < Z_COUNT as i32 && empty) { break; }
                    }
                    if z >= 0 && z < Z_COUNT as i32 { self.zone = z as usize; }
                    let target = match self.zone { Z_HERO => 0.0, Z_PLAT => 220.0 * u, Z_RECENT => 330.0 * u, _ => 520.0 * u };
                    self.home_scroll = target.min((self.home_content_h - (self.h - self.tb)).max(0.0));
                    if self.zone == Z_HERO { self.home_scroll = 0.0; }
                }
                if dx != 0 {
                    let z = self.zone;
                    let n = match z { Z_HERO => 2, Z_PLAT => self.plat_list.len(), Z_RECENT => self.recent.len(), _ => self.played.len() };
                    if z == Z_HERO && !self.recs.is_empty() && ((dx > 0 && self.zone_idx[Z_HERO] == 1) || (dx < 0 && self.zone_idx[Z_HERO] == 0)) {
                        self.hero_go(self.hero_i as i32 + dx);
                        return;
                    }
                    self.zone_idx[z] = (self.zone_idx[z] as i32 + dx).clamp(0, n.max(1) as i32 - 1) as usize;
                }
            }
            Sc::Panel => {
                if dy < 0 { self.panel_btn = if self.panel_btn == 1 { 0 } else { 2 }; }
                else if dy > 0 { self.panel_btn = if self.panel_btn == 2 { 0 } else { 1 }; }
                let n = self.order_sys.len();
                if dx != 0 && self.panel_btn == 0 && n > 0 {
                    self.panel_sel = (self.panel_sel as i32 + dx).clamp(0, n as i32 - 1) as usize;
                    self.panel_sel_t = self.t;
                }
            }
            Sc::Catalog => {
                let ns = self.cat_sel as i32 + dx + dy * self.cat_cols as i32;
                if ns >= 0 && (ns as usize) < self.order_cat.len() { self.cat_sel = ns as usize; }
            }
            Sc::Settings => {
                if dy != 0 && !self.srows.is_empty() { self.set_sel = (self.set_sel as i32 + dy).clamp(0, self.srows.len() as i32 - 1) as usize; }
                // ◀▶ trocam o valor: feito em pad_button, que tem a plataforma
            }
            Sc::Access | Sc::Sync => {}
            Sc::Profiles => self.profiles_dir(dx, dy),
            Sc::Achievements => {
                let n = self.ach_shown().len();
                if n > 0 {
                    let cols = self.ach_cols();
                    let ns = self.ach_sel as i32 + dx + dy * cols as i32;
                    if ns >= 0 && (ns as usize) < n { self.ach_sel = ns as usize; }
                }
            }
        }
    }

    pub(super) fn pad_button(&mut self, p: &mut Plat, b: Btn) {
        self.pad_mode = true;
        self.wake(0.5);
        if self.dlg_all > 0 {
            let running = self.net.st.core_state.load(Ordering::Acquire) == 1;
            match b {
                Btn::Left => self.dlg_all_sel = 1,
                Btn::Right => self.dlg_all_sel = 0,
                Btn::Up if self.dlg_all == 3 => self.upd_scroll = self.upd_scroll.saturating_sub(1),
                Btn::Down if self.dlg_all == 3 => self.upd_scroll += 1,
                Btn::B => self.back(),
                Btn::A => {
                    let act = match (self.dlg_all, self.dlg_all_sel, running) {
                        (3, 0, _) => A::UpdGo, (3, _, _) => A::AllLater,
                        (1, 0, _) => A::AllGo, (1, _, _) => A::AllLater,
                        (4, 0, _) => A::AvisoGo, (4, _, _) => A::AllLater,
                        (_, 1, true) => A::DlgCancel, _ => A::AllLater,
                    };
                    self.do_action(p, act, 0);
                }
                _ => {}
            }
            return;
        }
        if self.dlg_core { if matches!(b, Btn::B | Btn::A) { self.back(); } return; }
        if self.screen == Sc::Sync && b != Btn::Select { self.sync_pad(p, b); return; }
        let nset = SET_CATS.len();
        match b {
            Btn::Up => self.pad_dir(0, -1),
            Btn::Down => self.pad_dir(0, 1),
            Btn::Left | Btn::Right => {
                let dx = if b == Btn::Left { -1 } else { 1 };
                if self.screen == Sc::Settings {
                    if let Some(r) = self.srows.get(self.set_sel) {
                        if matches!(r.kind, RowKind::Choice | RowKind::Toggle) { let id = r.id; self.settings_change(p, id, dx); }
                    }
                } else { self.pad_dir(dx, 0); }
            }
            Btn::B => self.back(),
            Btn::L1 if self.screen == Sc::Achievements => { let n = conquistas::ACH_FILTERS.len(); self.do_action(p, A::AchFilter, (self.ach_filter + n - 1) % n); }
            Btn::R1 if self.screen == Sc::Achievements => { let n = conquistas::ACH_FILTERS.len(); self.do_action(p, A::AchFilter, (self.ach_filter + 1) % n); }
            Btn::L1 => if self.screen == Sc::Settings { self.set_cat = (self.set_cat + nset - 1) % nset; self.set_sel = 0; self.screen_t = self.t; } else { self.select_tab(self.tab as i32 - 1) },
            Btn::R1 => if self.screen == Sc::Settings { self.set_cat = (self.set_cat + 1) % nset; self.set_sel = 0; self.screen_t = self.t; } else { self.select_tab(self.tab as i32 + 1) },
            Btn::Select => self.do_action(p, A::Gear, 0),
            Btn::Y => match self.screen {
                Sc::Profiles => if self.prof_edit.is_none() { self.do_action(p, A::ProfManage, 0) },
                Sc::Panel => self.go(Sc::Catalog),
                Sc::Catalog => { self.cat_mode = (self.cat_mode + 1) % 3; self.rebuild_lists(); self.screen_t = self.t; }
                _ => {}
            },
            Btn::A | Btn::Start => match self.screen {
                Sc::Access => p.request_storage_access(),
                Sc::Profiles => self.profiles_press(p),
                Sc::Achievements => if self.ach_user.is_none() { p.ask_login(); },
                Sc::Home => {
                    match self.zone {
                        Z_HERO => {
                            if self.recs.is_empty() { self.do_action(p, if self.zone_idx[Z_HERO] == 1 { A::Rescan } else { A::Pick }, 0); }
                            else if self.zone_idx[Z_HERO] == 0 || b == Btn::Start { let gi = self.recs[self.hero_i].0; self.launch(p, gi); }
                            else if let Some(s) = self.games.get(self.recs[self.hero_i].0).map(|g| g.sys) { self.open_platform(s); }
                        }
                        Z_PLAT => if let Some(&s) = self.plat_list.get(self.zone_idx[Z_PLAT]) { self.open_platform(s); },
                        Z_RECENT => if let Some(&gi) = self.recent.get(self.zone_idx[Z_RECENT]) { self.do_action(p, A::Game, gi); },
                        _ => if let Some(&gi) = self.played.get(self.zone_idx[Z_TOP]) { self.do_action(p, A::Game, gi); },
                    }
                }
                Sc::Panel => {
                    if self.panel_btn == 2 { self.go(Sc::Catalog); }
                    else if let Some(&gi) = self.order_sys.get(self.panel_sel) { self.launch(p, gi); }
                }
                Sc::Catalog => if !self.order_cat.is_empty() { self.do_action(p, A::CatGame, self.cat_sel); },
                Sc::Settings => if let Some(r) = self.srows.get(self.set_sel) { if r.kind != RowKind::Info { let id = r.id; self.settings_change(p, id, 0); } },
                Sc::Sync => {}
            },
            _ => {}
        }
    }
}
