//! Barra do topo: logo, abas das plataformas, troféu, engrenagem e avatar do perfil.
use super::*;

impl Central {
    pub(super) fn draw_topbar(&mut self, g: &mut Gfx) {
        let (u, w, tb) = (self.u, self.w, self.tb);
        g.rect(0.0, 0.0, w, tb, BG, 0.92);
        g.rect(0.0, tb - 1.0, w, 1.0, LINE, 1.0);
        let mut x = self.padl;
        self.logo(g, x, tb / 2.0 - 9.0 * u, 18.0 * u, self.accent, 1.0);
        x += 26.0 * u;
        let w1 = g.text(F_TITLE, 19.0 * u, x, tb / 2.0 + 7.5 * u, TEXT, 1.0, "SING", 0.4 * u);
        g.text(F_TITLE, 19.0 * u, x + w1 + 5.0 * u, tb / 2.0 + 7.5 * u, self.accent, 1.0, "ARCADE", 0.4 * u);
        let tx0 = x + 120.0 * u;
        let avail = w - self.padr - 138.0 * u - tx0;
        let n = self.tabs_sys.len();
        let mut pos = Vec::with_capacity(n + 1);
        let mut wid = Vec::with_capacity(n + 1);
        let mut cx = 0.0;
        for i in 0..=n {
            let tw = if i == 0 { g.text_w(F_TEXT, 12.5 * u, "Todas", 0.0) + 26.0 * u } else {
                let s = self.tabs_sys[i - 1];
                g.text_w(F_TEXT, 12.5 * u, SYSTEMS[s].name, 0.0) + g.text_w(F_MONO, 9.0 * u, &self.count_by_sys[s].to_string(), 0.0) + 44.0 * u
            };
            pos.push(cx);
            wid.push(tw);
            cx += tw + 4.0 * u;
        }
        let tab = self.tab.min(n);
        let mut want = self.tabs_scroll;
        if pos[tab] - want < 0.0 { want = pos[tab]; }
        if pos[tab] + wid[tab] - want > avail { want = pos[tab] + wid[tab] - avail; }
        if self.tc.down && self.tc_target == Tg::Tabs { want = self.tabs_scroll; }
        let maxs = (cx - avail).max(0.0);
        want = want.clamp(0.0, maxs);
        let dt = self.dt as f32;
        self.tabs_scroll = approach(self.tabs_scroll, want, dt, 14.0);
        if (self.tabs_scroll - want).abs() > 0.5 { self.wake(0.05); }
        let hx = tx0 + pos[tab] - self.tabs_scroll;
        let hw = wid[tab];
        if self.tab_hl_w <= 0.0 { self.tab_hl_x = hx; self.tab_hl_w = hw; }
        self.tab_hl_x = approach(self.tab_hl_x, hx, dt, 18.0);
        self.tab_hl_w = approach(self.tab_hl_w, hw, dt, 18.0);
        if (self.tab_hl_x - hx).abs() > 0.5 || (self.tab_hl_w - hw).abs() > 0.5 { self.wake(0.05); }
        g.clip(tx0 - 4.0 * u, 0.0, avail + 8.0 * u, tb);
        let th = 28.0 * u;
        let ty = tb / 2.0 - th / 2.0;
        g.para(self.tab_hl_x, ty, self.tab_hl_w, th, 5.0 * u, self.accent, 1.0);
        for i in 0..=n {
            let bx = tx0 + pos[i] - self.tabs_scroll;
            if bx > tx0 + avail || bx + wid[i] < tx0 - 4.0 * u { continue; }
            let over = (bx + wid[i]).min(self.tab_hl_x + self.tab_hl_w) - bx.max(self.tab_hl_x);
            let on = over > wid[i] * 0.5;
            let tcol = if on { BG } else if i == tab { TEXT } else { SOFT };
            if i == 0 { g.text(F_TEXT, 12.5 * u, bx + 13.0 * u, tb / 2.0 + 4.5 * u, tcol, 1.0, "Todas", 0.0); }
            else {
                let s = self.tabs_sys[i - 1];
                Self::diamond(g, bx + 16.0 * u, tb / 2.0, 4.0 * u, if on { BG } else { SYSTEMS[s].accent }, 1.0);
                let nw = g.text(F_TEXT, 12.5 * u, bx + 26.0 * u, tb / 2.0 + 4.5 * u, tcol, 1.0, SYSTEMS[s].name, 0.0);
                g.text(F_MONO, 9.0 * u, bx + 32.0 * u + nw, tb / 2.0 + 4.0 * u, if on { BG } else { MUTED }, 1.0, &self.count_by_sys[s].to_string(), 0.0);
            }
            self.hit(bx, ty, wid[i], th, A::Tab, i);
        }
        g.noclip();
        if self.tabs_scroll > 1.0 { g.rect_hgrad(tx0 - 4.0 * u, 0.0, 24.0 * u, tb - 1.0, BG, 1.0, BG, 0.0); }
        if self.tabs_scroll < maxs - 1.0 { g.rect_hgrad(tx0 + avail - 20.0 * u, 0.0, 24.0 * u, tb - 1.0, BG, 0.0, BG, 1.0); }
        self.hit(tx0, 0.0, avail, tb, A::Drag, 0);
        // engrenagem
        let gs = 32.0 * u;
        let (gx, gy) = (w - self.padr - gs, tb / 2.0 - gs / 2.0);
        let gon = self.screen == Sc::Settings;
        g.rect(gx, gy, gs, gs, if gon { self.accent } else { BG }, 1.0);
        g.stroke_rect(gx, gy, gs, gs, u, if gon { self.accent } else { LINE }, 1.0);
        Self::gear(g, gx + gs / 2.0, gy + gs / 2.0, 8.0 * u, if gon { BG } else { TEXT }, 1.0);
        self.hit(gx - 6.0 * u, 0.0, gs + 12.0 * u, tb, A::Gear, 0);
        // troféu: conquistas
        let tx = gx - gs - 10.0 * u;
        let ton = self.screen == Sc::Achievements;
        g.rect(tx, gy, gs, gs, if ton { self.accent } else { BG }, 1.0);
        g.stroke_rect(tx, gy, gs, gs, u, if ton { self.accent } else { LINE }, 1.0);
        Self::trophy(g, tx + gs / 2.0, gy + gs / 2.0 - u, 8.0 * u, if ton { BG } else { TEXT }, 1.0);
        if !self.ach_banners.is_empty() || self.ach_queue > 0 { g.circle(tx + gs - 4.0 * u, gy + 4.0 * u, 3.0 * u, if self.ach_queue > 0 { YELLOW } else { self.accent }, 1.0); }
        self.hit(tx - 4.0 * u, 0.0, gs + 8.0 * u, tb, A::Trophy, 0);
        // avatar do perfil: volta para "quem vai jogar?"
        let asz = 26.0 * u;
        let ax = tx - 10.0 * u - asz;
        let pr = self.cur_profile().clone();
        Self::avatar(g, ax, tb / 2.0 - asz / 2.0, asz, &pr, 1.0);
        self.hit(ax - 6.0 * u, 0.0, asz + 10.0 * u, tb, A::Avatar, 0);
    }
}
