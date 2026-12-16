//! Opções do núcleo.
//! Prioridade: padrão do núcleo < ajustes automáticos da central (`--set`) < escolha da pessoa no menu.
//! O arquivo guarda só o que a pessoa mudou, no formato do RetroArch (`chave = "valor"`).
use crate::ffi::*;
use std::ffi::{c_char, CStr, CString};

pub struct CoreOpt {
    pub key: String,
    pub desc: String,
    pub info: String,
    pub category: String,
    pub vals: Vec<CString>,
    pub labels: Vec<String>,
    pub cur: usize,
    pub def: usize,
    pub visible: bool,
    pub user_set: bool,
}

impl CoreOpt {
    pub fn value(&self) -> &str { self.vals.get(self.cur).and_then(|v| v.to_str().ok()).unwrap_or("") }
    pub fn label(&self) -> &str { self.labels.get(self.cur).map(|s| s.as_str()).unwrap_or("") }
}

#[derive(Default)]
pub struct Options {
    pub list: Vec<CoreOpt>,
    pub updated: bool,
    /// O PRIMEIRO --set de cada chave vale (ajuste do aparelho vem antes do padrão do console).
    forced: Vec<(String, CString)>,
    saved: Vec<(String, CString)>,
    pub file: Option<std::path::PathBuf>,
    pub update_display: Option<unsafe extern "C" fn() -> bool>,
}

pub(crate) unsafe fn cstr(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
}

impl Options {
    pub fn load_file(&mut self, path: &std::path::Path) {
        self.file = Some(path.to_path_buf());
        let Ok(text) = std::fs::read_to_string(path) else { return };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { continue; }
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim().trim_matches('"');
            if let Ok(c) = CString::new(v) { self.saved.push((k.trim().to_string(), c)); }
        }
    }

    pub fn save_file(&self, core_name: &str) {
        let Some(file) = &self.file else { return };
        let mut out = format!("# Sing Arcade: opcoes escolhidas no menu do jogo ({core_name})\n");
        for (k, v) in &self.saved {
            if !self.list.iter().any(|o| &o.key == k) {
                out += &format!("{k} = \"{}\"\n", v.to_string_lossy());
            }
        }
        for o in self.list.iter().filter(|o| o.user_set) {
            out += &format!("{} = \"{}\"\n", o.key, o.value());
        }
        let _ = crate::gravar_atomico(file, out.as_bytes());
    }

    pub fn add_forced(&mut self, kv: &str) {
        let Some((k, v)) = kv.split_once('=') else { return };
        if self.forced.iter().any(|(fk, _)| fk == k) { return; }
        if let Ok(c) = CString::new(v) { self.forced.push((k.to_string(), c)); }
    }

    fn saved_value(&self, key: &str) -> Option<&CString> { self.saved.iter().find(|(k, _)| k == key).map(|(_, v)| v) }
    fn forced_value(&self, key: &str) -> Option<&CString> { self.forced.iter().find(|(k, _)| k == key).map(|(_, v)| v) }

    pub fn find(&self, key: &str) -> Option<usize> { self.list.iter().position(|o| o.key == key) }

    fn new_opt(&mut self, key: &str) -> usize {
        let fresh = CoreOpt {
            key: key.to_string(), desc: String::new(), info: String::new(), category: String::new(),
            vals: Vec::new(), labels: Vec::new(), cur: 0, def: 0, visible: true, user_set: false,
        };
        match self.find(key) {
            Some(i) => { self.list[i] = fresh; i }
            None => { self.list.push(fresh); self.list.len() - 1 }
        }
    }

    fn settle(&mut self, i: usize, def: Option<String>) {
        let find = |o: &CoreOpt, v: Option<&CString>| v.and_then(|v| o.vals.iter().position(|x| x == v));
        let forced = self.forced_value(&self.list[i].key).cloned();
        let saved = self.saved_value(&self.list[i].key).cloned();
        let o = &mut self.list[i];
        let d = def.and_then(|d| o.vals.iter().position(|x| x.to_bytes() == d.as_bytes())).unwrap_or(0);
        o.def = d;
        o.cur = d;
        if let Some(f) = find(o, forced.as_ref()) { o.cur = f; }
        if let Some(s) = find(o, saved.as_ref()) { o.cur = s; o.user_set = true; }
        self.updated = true;
    }

    unsafe fn push_values(o: &mut CoreOpt, values: &[CoreOptionValue; NUM_CORE_OPTION_VALUES_MAX]) {
        for v in values.iter() {
            if v.value.is_null() { break; }
            let val = CStr::from_ptr(v.value).to_owned();
            let label = if v.label.is_null() { val.to_string_lossy().into_owned() } else { cstr(v.label) };
            o.vals.push(val);
            o.labels.push(label);
        }
    }

    /// # Safety
    /// `opts` precisa ser nulo ou apontar para o que o núcleo passou no SET_CORE_OPTIONS*/SET_VARIABLES,
    /// válido durante a chamada, com a lista terminando numa entrada de `key` nulo.
    pub unsafe fn register_v2(&mut self, opts: *const CoreOptionsV2) {
        if opts.is_null() || (*opts).definitions.is_null() { return; }
        let mut d = (*opts).definitions;
        while !(*d).key.is_null() {
            let def = &*d;
            let i = self.new_opt(&cstr(def.key));
            let o = &mut self.list[i];
            o.desc = cstr(if !def.desc_categorized.is_null() && !def.category_key.is_null() { def.desc_categorized } else { def.desc });
            o.info = cstr(def.info);
            if !def.category_key.is_null() && !(*opts).categories.is_null() {
                let mut c = (*opts).categories;
                while !(*c).key.is_null() {
                    if CStr::from_ptr((*c).key) == CStr::from_ptr(def.category_key) { o.category = cstr((*c).desc); }
                    c = c.add(1);
                }
            }
            Self::push_values(o, &def.values);
            let dv = if def.default_value.is_null() { None } else { Some(cstr(def.default_value)) };
            self.settle(i, dv);
            d = d.add(1);
        }
    }

    /// # Safety
    /// `d` precisa ser nulo ou apontar para o que o núcleo passou no SET_CORE_OPTIONS*/SET_VARIABLES,
    /// válido durante a chamada, com a lista terminando numa entrada de `key` nulo.
    pub unsafe fn register_v1(&mut self, mut d: *const CoreOptionDefinition) {
        while !d.is_null() && !(*d).key.is_null() {
            let def = &*d;
            let i = self.new_opt(&cstr(def.key));
            let o = &mut self.list[i];
            o.desc = cstr(def.desc);
            o.info = cstr(def.info);
            Self::push_values(o, &def.values);
            let dv = if def.default_value.is_null() { None } else { Some(cstr(def.default_value)) };
            self.settle(i, dv);
            d = d.add(1);
        }
    }

    /// Traduções: troca descrições e rótulos pelos do idioma local, quando o núcleo manda.
    ///
    /// # Safety
    /// `d` precisa ser nulo ou apontar para o que o núcleo passou no SET_CORE_OPTIONS*/SET_VARIABLES,
    /// válido durante a chamada, com a lista terminando numa entrada de `key` nulo.
    pub unsafe fn localize_v1(&mut self, mut d: *const CoreOptionDefinition) {
        while !d.is_null() && !(*d).key.is_null() {
            let def = &*d;
            if let Some(i) = self.find(&cstr(def.key)) {
                let o = &mut self.list[i];
                if !def.desc.is_null() { o.desc = cstr(def.desc); }
                if !def.info.is_null() { o.info = cstr(def.info); }
                Self::relabel(o, &def.values);
            }
            d = d.add(1);
        }
    }

    /// # Safety
    /// `local` precisa ser nulo ou apontar para o que o núcleo passou no SET_CORE_OPTIONS*/SET_VARIABLES,
    /// válido durante a chamada, com a lista terminando numa entrada de `key` nulo.
    pub unsafe fn localize_v2(&mut self, local: *const CoreOptionsV2) {
        if local.is_null() || (*local).definitions.is_null() { return; }
        let mut d = (*local).definitions;
        while !(*d).key.is_null() {
            let def = &*d;
            if let Some(i) = self.find(&cstr(def.key)) {
                let o = &mut self.list[i];
                let desc = if !def.desc_categorized.is_null() && !def.category_key.is_null() { def.desc_categorized } else { def.desc };
                if !desc.is_null() { o.desc = cstr(desc); }
                if !def.info.is_null() { o.info = cstr(def.info); }
                Self::relabel(o, &def.values);
                if !def.category_key.is_null() && !(*local).categories.is_null() {
                    let mut c = (*local).categories;
                    while !(*c).key.is_null() {
                        if CStr::from_ptr((*c).key) == CStr::from_ptr(def.category_key) && !(*c).desc.is_null() { o.category = cstr((*c).desc); }
                        c = c.add(1);
                    }
                }
            }
            d = d.add(1);
        }
    }

    unsafe fn relabel(o: &mut CoreOpt, values: &[CoreOptionValue; NUM_CORE_OPTION_VALUES_MAX]) {
        for v in values.iter() {
            if v.value.is_null() { break; }
            if v.label.is_null() { continue; }
            let val = CStr::from_ptr(v.value);
            if let Some(k) = o.vals.iter().position(|x| x.as_c_str() == val) { o.labels[k] = cstr(v.label); }
        }
    }

    /// Formato antigo: "Descrição; valor1|valor2|valor3" (o primeiro é o padrão).
    ///
    /// # Safety
    /// `v` precisa ser nulo ou apontar para o que o núcleo passou no SET_CORE_OPTIONS*/SET_VARIABLES,
    /// válido durante a chamada, com a lista terminando numa entrada de `key` nulo.
    pub unsafe fn register_legacy(&mut self, mut v: *const Variable) {
        while !v.is_null() && !(*v).key.is_null() {
            let key = cstr((*v).key);
            let value = cstr((*v).value);
            v = v.add(1);
            let Some((desc, list)) = value.split_once(';') else { continue };
            let i = self.new_opt(&key);
            let o = &mut self.list[i];
            o.desc = desc.to_string();
            for t in list.trim_start().split('|').filter(|t| !t.is_empty()) {
                if let Ok(c) = CString::new(t) { o.vals.push(c); o.labels.push(t.to_string()); }
            }
            let def = o.vals.first().map(|c| c.to_string_lossy().into_owned());
            self.settle(i, def);
        }
    }

    /// Ponteiro estável para o valor atual (vive enquanto a opção não for registrada de novo).
    pub fn get_ptr(&self, key: &str) -> *const c_char {
        if let Some(i) = self.find(key) {
            let o = &self.list[i];
            if let Some(v) = o.vals.get(o.cur) { return v.as_ptr(); }
        }
        // pedida mas nunca registrada: aceita o valor salvo ou o forçado pela central
        self.saved_value(key).or_else(|| self.forced_value(key)).map(|c| c.as_ptr()).unwrap_or(std::ptr::null())
    }

    pub fn set_visible(&mut self, key: &str, visible: bool) {
        if let Some(i) = self.find(key) { self.list[i].visible = visible; }
    }

    pub fn cycle(&mut self, index: usize, dir: i32) {
        let Some(o) = self.list.get_mut(index) else { return };
        let n = o.vals.len() as i32;
        if n == 0 { return; }
        o.cur = ((o.cur as i32 + dir).rem_euclid(n)) as usize;
        o.user_set = true;
        self.updated = true;
        if let Some(f) = self.update_display { unsafe { f(); } }
    }

    pub fn set_value(&mut self, key: &str, val: &str) -> bool {
        let Some(i) = self.find(key) else { return false };
        let o = &mut self.list[i];
        match o.vals.iter().position(|v| v.to_bytes() == val.as_bytes()) {
            Some(k) => { o.cur = k; self.updated = true; true }
            None => false,
        }
    }
}
