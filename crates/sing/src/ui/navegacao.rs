//! Navegação entre as telas e o que cada ação (toque, clique ou botão) faz.
use super::*;

impl Central {
    pub(super) fn go(&mut self, sc: Sc) {
        if sc == self.screen { return; }
        if sc != Sc::Sync { self.sync = None; }
        self.screen = sc;
        self.screen_t = self.t;
        self.hits.clear();
        if sc == Sc::Catalog { self.cat_scroll = 0.0; self.cat_vel = 0.0; }
        if sc == Sc::Settings { self.set_sel = 0; self.set_scroll = 0.0; }
        if let Some(g) = self.gfx.as_mut() { self.covers.trim(g, 24); }
        self.wake(0.7);
    }

    pub(super) fn select_tab(&mut self, t: i32) {
        let t = t.clamp(0, self.tabs_sys.len() as i32) as usize;
        self.tab = t;
        self.panel_sel = 0;
        self.panel_x = 0.0;
        self.panel_sel_t = self.t;
        self.panel_btn = 0;
        self.cat_sel = 0;
        self.rebuild_lists();
        self.set_accent(Self::sys_accent(self.cur_sys()));
        self.go(if t == 0 { Sc::Home } else { Sc::Panel });
        if t > 0 { self.screen_t = self.t; }
        self.wake(0.7);
    }

    pub(super) fn open_platform(&mut self, sys: usize) {
        if let Some(i) = self.tabs_sys.iter().position(|&s| s == sys) { self.select_tab(i as i32 + 1); }
    }

    pub(super) fn hero_go(&mut self, i: i32) {
        if self.recs.is_empty() { return; }
        let n = self.recs.len() as i32;
        self.hero_i = ((i % n + n) % n) as usize;
        self.hero_t = self.t;
        self.hero_switch_at = self.t + 8.0;
        let s = self.games.get(self.recs[self.hero_i].0).map(|g| g.sys);
        self.set_accent(Self::sys_accent(s));
        self.wake(0.7);
    }

    pub(super) fn back(&mut self) {
        if self.dlg_all > 0 { self.dlg_all = 0; self.wake(0.3); return; }
        if self.dlg_core { self.dlg_core = false; self.net.cancel(); return; }
        match self.screen {
            Sc::Catalog => self.go(Sc::Panel),
            Sc::Sync => self.sync_back(),
            Sc::Achievements => { let f = self.ach_from; self.go(f); }
            Sc::Profiles => {
                if self.prof_edit.is_some() { self.prof_edit = None; self.wake(0.3); }
                else if self.prof_manage { self.prof_manage = false; self.screen_t = self.t; self.wake(0.5); }
                else { self.prof_sel = self.prof; self.profile_go(); }
            }
            Sc::Settings => { self.go(if self.tab > 0 { Sc::Panel } else { Sc::Home }); self.set_accent(Self::sys_accent(self.cur_sys())); }
            Sc::Panel => self.select_tab(0),
            Sc::Home if self.home_scroll > 10.0 * self.u => { self.home_scroll = 0.0; self.wake(0.5); }
            _ => self.running = false,
        }
    }

    pub(super) fn open_achievements(&mut self) {
        if self.screen != Sc::Achievements { self.ach_from = if self.screen == Sc::Settings { Sc::Home } else { self.screen }; }
        self.ach_refresh();
        self.ach_sel = 0;
        self.ach_scroll = 0.0;
        self.go(Sc::Achievements);
    }

    pub(super) fn do_action(&mut self, p: &mut Plat, act: A, arg: usize) {
        match act {
            A::Tab => self.select_tab(arg as i32),
            A::Gear => if self.screen == Sc::Settings { self.back() } else { self.go(Sc::Settings) },
            A::Trophy => if self.screen == Sc::Achievements { self.back() } else { self.open_achievements() },
            A::AchFilter => { self.ach_filter = arg; self.ach_sel = 0; self.ach_scroll = 0.0; self.screen_t = self.t; self.wake(0.5); }
            A::AchLogin => p.ask_login(),
            A::Avatar | A::ProfPick | A::ProfNew | A::ProfGo | A::ProfManage | A::ProfRename | A::ProfDelete | A::ProfEditClose => self.profile_action(p, act, arg),
            A::HeroPlay | A::Play => self.launch(p, arg),
            A::HeroPanel | A::Platform => self.open_platform(arg),
            A::HeroDot => self.hero_go(arg as i32),
            A::Game => {
                let Some(sys) = self.games.get(arg).map(|g| g.sys) else { return };
                self.open_platform(sys);
                if let Some(i) = self.order_sys.iter().position(|&x| x == arg) { self.panel_sel = i; }
                self.panel_sel_t = self.t;
            }
            A::PanelGame => {
                if arg == self.panel_sel { if let Some(&gi) = self.order_sys.get(arg) { self.launch(p, gi); } }
                else { self.panel_sel = arg; self.panel_sel_t = self.t; self.wake(0.7); }
            }
            A::Catalog => self.go(Sc::Catalog),
            A::BackPanel => self.go(Sc::Panel),
            A::CatMode => { self.cat_mode = arg as i32; self.rebuild_lists(); self.screen_t = self.t; self.cat_scroll = 0.0; self.wake(0.6); }
            A::CatGame => {
                if let Some(&gi) = self.order_cat.get(arg) {
                    if let Some(i) = self.order_sys.iter().position(|&x| x == gi) { self.panel_sel = i; self.panel_sel_t = self.t; }
                    self.launch(p, gi);
                }
            }
            A::SetCat => { self.set_cat = arg; self.set_sel = 0; self.set_scroll = 0.0; self.screen_t = self.t; self.wake(0.5); }
            A::SetRow | A::SetLeft | A::SetRight => {
                self.set_sel = arg;
                self.build_settings(p);
                if let Some(id) = self.srows.get(arg).map(|r| r.id) {
                    self.settings_change(p, id, match act { A::SetLeft => -1, A::SetRight => 1, _ => 0 });
                }
                self.wake(0.3);
            }
            A::Access => p.request_storage_access(),
            A::Pick => p.pick_folder(),
            A::Rescan => { self.procurar_jogos(p); self.show_toast("Procurando jogos…", 2.0); }
            A::DlgCancel => { if self.dlg_all > 0 { self.dlg_all = 0; } self.dlg_core = false; self.net.cancel(); self.wake(0.3); }
            A::AllGo => {
                let mut m = self.missing_cores();
                if let Some(k) = std::env::var("SING_TESTE_MAX").ok().and_then(|v| v.parse().ok()) { m.truncate(k); }
                if !m.is_empty() { self.net.core_all(m); }
                self.dlg_all = 2; self.dlg_all_sel = 0; self.dlg_t = self.t; self.wake(0.5);
            }
            A::AllLater => { self.dlg_all = 0; self.wake(0.3); }
            A::AvisoGo => self.aviso_aceito(p),
            A::UpdGo => {
                self.dlg_all = 0;
                self.upd_forced = true;
                self.net.update_install();
                self.show_toast("Baixando a atualização… (progresso em Configurações → Sobre)", 3.0);
            }
            A::SyncRow | A::SyncLeft | A::SyncRight | A::SyncBtn => self.sync_action(p, act, arg),
            A::Drag | A::HeroDrag => {}
        }
    }
}
