//! Tela de acesso aos arquivos (Android, primeira vez).
use super::*;

impl Central {
    pub(super) fn draw_access(&mut self, g: &mut Gfx) {
        let u = self.u;
        let a = ease_out((self.t - self.screen_t) / 0.5) as f32;
        let (x, y) = (self.padl, self.tb + 70.0 * u);
        let rise = (1.0 - a) * 14.0 * u;
        self.mono_label(g, x, y - 20.0 * u, "PRIMEIRO PASSO", self.accent, a);
        g.text(F_TITLE, 56.0 * u, x, y + 40.0 * u + rise, TEXT, a, "PRECISO VER", 0.0);
        g.text(F_TITLE, 56.0 * u, x, y + 98.0 * u + rise, TEXT, a, "SEUS JOGOS", 0.0);
        g.text_outline(F_TITLE, 150.0 * u, self.w * 0.55, y + 120.0 * u, 1.2 * u, LINE, a, "ROMS", 0.0);
        g.text_wrap(F_TEXT, 13.0 * u, x, y + 132.0 * u, 18.0 * u, self.w * 0.52, SOFT, a,
            "O Android pede a permissão “Acesso a todos os arquivos” para ler a pasta de ROMs e guardar saves em SingArcade. A central não lê mais nada além disso.", 4);
        let by = y + 132.0 * u + g.text_wrap_h() + 22.0 * u;
        let pm = self.pad_mode;
        self.btn_primary(g, x, by, 150.0 * u, 40.0 * u, "Dar acesso", pm, A::Access, 0, a);
    }
}
