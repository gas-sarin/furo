use crate::game::{Game, RESTORE};
use std::{fs, path::PathBuf, process::Command};
use tiny_skia::*;

const CARD: u32 = 0x0e0e12;
const CHIP: u32 = 0x1c1c24;
const ACC: u32 = 0xc7a1ff;
const FG: u32 = 0xeceaf4;
const DIM: u32 = 0x8b879c;

#[derive(Clone, Copy)]
pub enum Act { Tab(usize), Play(usize), Edit(usize), Toggle(usize), Res(u32), Fps(u32), Hz(u32), Perf, Dnd, Kill, Compile }

pub struct App { dir: PathBuf, games: Vec<Game>, apps: Vec<String>, tab: usize, sel: usize, pub scroll: f32, max: f32, msg: String, modo: Modo, font: fontdue::Font, hits: Vec<(Rect, Act)> }

#[derive(Clone, Copy, PartialEq)]
pub enum Modo { Root, Shizuku, Normal }

fn sh(prog: &str, c: &str) -> String {
    Command::new(prog).args(["-c", c]).env("RISH_APPLICATION_ID", "com.termux").output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}
impl Modo {
    fn detectar() -> Self {
        if sh("su", "id -u").trim() == "0" { Modo::Root }
        else if matches!(sh("rish", "id -u").trim(), "2000" | "0") { Modo::Shizuku }
        else { Modo::Normal }
    }
    fn run(self, c: &str) -> String {
        sh(match self { Modo::Root => "su", Modo::Shizuku => "rish", Modo::Normal => "sh" }, c)
    }
}
fn paint(c: u32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255);
    p.anti_alias = true;
    p
}

struct Cv<'a> { pm: &'a mut Pixmap, s: f32, font: &'a fontdue::Font, hits: &'a mut Vec<(Rect, Act)> }
impl Cv<'_> {
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        let s = self.s;
        let (x, y, w, h, r) = (x * s, y * s, w * s, h * s, (r * s).min(h * s / 2.0));
        let mut b = PathBuilder::new();
        b.move_to(x + r, y);
        b.line_to(x + w - r, y); b.quad_to(x + w, y, x + w, y + r);
        b.line_to(x + w, y + h - r); b.quad_to(x + w, y + h, x + w - r, y + h);
        b.line_to(x + r, y + h); b.quad_to(x, y + h, x, y + h - r);
        b.line_to(x, y + r); b.quad_to(x, y, x + r, y);
        if let Some(p) = b.finish() { self.pm.fill_path(&p, &paint(c), FillRule::Winding, Transform::identity(), None); }
    }
    fn text(&mut self, x: f32, y: f32, size: f32, c: u32, t: &str) {
        let (w, h) = (self.pm.width() as i32, self.pm.height() as i32);
        let mut pen = x * self.s;
        let data = self.pm.data_mut();
        for ch in t.chars() {
            let (m, bmp) = self.font.rasterize(ch, size * self.s);
            let top = (y * self.s) as i32 - m.height as i32 - m.ymin;
            for (i, &a) in bmp.iter().enumerate() {
                let (px, py) = (pen as i32 + m.xmin + (i % m.width) as i32, top + (i / m.width) as i32);
                if a == 0 || px < 0 || py < 0 || px >= w || py >= h { continue; }
                let o = ((py * w + px) * 4) as usize;
                for k in 0..3 {
                    let f = (c >> (16 - 8 * k)) & 255;
                    data[o + k] = ((f * a as u32 + data[o + k] as u32 * (255 - a as u32)) / 255) as u8;
                }
            }
            pen += m.advance_width;
        }
    }
    fn button(&mut self, x: f32, y: f32, w: f32, t: &str, on: bool, a: Act) {
        self.rect(x, y, w, 40.0, 20.0, if on { ACC } else { CHIP });
        let tw: f32 = t.chars().map(|c| self.font.metrics(c, 14.0).advance_width).sum();
        self.text(x + (w - tw) / 2.0, y + 25.0, 14.0, if on { 0x000000 } else { FG }, t);
        self.hit(x, y, w, 40.0, a);
    }
    fn hit(&mut self, x: f32, y: f32, w: f32, h: f32, a: Act) {
        let s = self.s;
        if let Some(r) = Rect::from_xywh(x * s, y * s, w * s, h * s) { self.hits.push((r, a)); }
    }
}

fn nome(p: &str) -> String { p.chars().take(34).collect() }

impl App {
    pub fn new() -> Self {
        let home = std::env::var("HOME").unwrap_or_default();
        let dir = PathBuf::from(&home).join(".config/furo");
        let _ = fs::create_dir_all(&dir);
        let modo = Modo::detectar();
        if modo != Modo::Normal { modo.run(&format!("[ -f {RESTORE} ] && sh {RESTORE} && rm {RESTORE}")); }
        let games = fs::read_to_string(dir.join("games.txt")).unwrap_or_default().lines().filter_map(Game::load).collect();
        let apps = modo.run("pm list packages -3").lines().filter_map(|l| l.strip_prefix("package:").map(String::from)).collect();
        let bytes = [format!("{home}/.termux/font.ttf"), "/system/fonts/Roboto-Regular.ttf".into()]
            .iter().find_map(|p| fs::read(p).ok()).expect("nenhuma fonte encontrada");
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).expect("fonte inválida");
        let msg = match modo { Modo::Root => "root", Modo::Shizuku => "Shizuku", Modo::Normal => "modo normal" }.into();
        App { dir, games, apps, tab: 0, sel: 0, scroll: 0.0, max: 0.0, msg, modo, font, hits: vec![] }
    }

    pub fn draw(&mut self, pm: &mut Pixmap) {
        pm.fill(Color::BLACK);
        self.hits.clear();
        let s = pm.width().min(pm.height()) as f32 / 400.0;
        let (w, h) = (pm.width() as f32 / s, pm.height() as f32 / s);
        let mut c = Cv { pm, s, font: &self.font, hits: &mut self.hits };
        let mut y = 130.0 - self.scroll;
        let cw = w - 32.0;
        match self.tab {
            0 => {
                if self.games.is_empty() { c.text(28.0, y + 30.0, 15.0, DIM, "Nenhum jogo. Toque em Adicionar."); }
                for (i, g) in self.games.iter().enumerate() {
                    c.rect(16.0, y, cw, 104.0, 24.0, CARD);
                    c.text(32.0, y + 32.0, 15.0, FG, &nome(&g.pkg));
                    c.button(32.0, y + 50.0, 120.0, "Jogar", true, Act::Play(i));
                    c.button(162.0, y + 50.0, 100.0, "Ajustar", false, Act::Edit(i));
                    y += 116.0;
                }
            }
            1 => for (i, p) in self.apps.iter().enumerate() {
                let on = self.games.iter().any(|g| &g.pkg == p);
                c.rect(16.0, y, cw, 52.0, 18.0, CARD);
                c.text(32.0, y + 31.0, 13.0, FG, &nome(p));
                c.rect(w - 56.0, y + 16.0, 20.0, 20.0, 10.0, if on { ACC } else { CHIP });
                c.hit(16.0, y, cw, 52.0, Act::Toggle(i));
                y += 60.0;
            },
            _ => if let Some(g) = self.games.get(self.sel) {
                c.text(28.0, y + 16.0, 15.0, ACC, &nome(&g.pkg));
                if self.modo == Modo::Normal { c.text(28.0, y + 36.0, 12.0, DIM, "Ajustes precisam de root ou Shizuku"); y += 20.0; }
                y += 36.0;
                let linhas: [(&str, u32, [u32; 5], fn(u32) -> Act); 3] = [
                    ("Resolução %", g.escala, [50, 60, 70, 80, 100], Act::Res),
                    ("FPS (0 = padrão)", g.fps, [0, 30, 45, 60, 90], Act::Fps),
                    ("Tela Hz (0 = padrão)", g.hz, [0, 60, 90, 120, 144], Act::Hz)];
                for (t, v, ops, act) in linhas {
                    c.rect(16.0, y, cw, 90.0, 24.0, CARD);
                    c.text(32.0, y + 26.0, 13.0, DIM, t);
                    let bw = (cw - 56.0) / 5.0;
                    for (i, o) in ops.iter().enumerate() {
                        c.button(32.0 + i as f32 * (bw + 6.0), y + 38.0, bw, &o.to_string(), v == *o, act(*o));
                    }
                    y += 100.0;
                }
                for (t, on, a) in [("CPU no máximo", g.perf, Act::Perf), ("Não perturbe", g.dnd, Act::Dnd), ("Matar tudo (inclui Termux)", g.matar, Act::Kill)] {
                    c.button(16.0, y, cw, t, on, a);
                    y += 50.0;
                }
                c.button(16.0, y + 8.0, cw, "Compilar jogo (demora)", false, Act::Compile);
                y += 60.0;
            } else { c.text(28.0, y + 30.0, 15.0, DIM, "Escolha um jogo em Jogos."); }
        }
        self.max = (y + self.scroll - h + 24.0).max(0.0);
        c.rect(0.0, 0.0, w, 118.0, 0.0, 0x000000);
        c.text(24.0, 44.0, 28.0, FG, "Furo");
        c.text(100.0, 42.0, 13.0, ACC, &self.msg);
        let tw = (w - 48.0) / 3.0;
        for (i, t) in ["Jogos", "Adicionar", "Ajustes"].iter().enumerate() {
            c.button(16.0 + i as f32 * (tw + 8.0), 66.0, tw, t, self.tab == i, Act::Tab(i));
        }
    }

    pub fn drag(&mut self, dy: f32) { self.scroll = (self.scroll - dy).clamp(0.0, self.max); }

    pub fn tap(&mut self, x: f32, y: f32) {
        let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left() && x <= r.right() && y >= r.top() && y <= r.bottom()).map(|h| h.1) else { return };
        match a {
            Act::Tab(t) => { self.tab = t; self.scroll = 0.0; }
            Act::Edit(i) => { self.sel = i; self.tab = 2; self.scroll = 0.0; }
            Act::Toggle(i) => {
                let p = &self.apps[i];
                if self.games.iter().any(|g| &g.pkg == p) { self.games.retain(|g| &g.pkg != p); self.sel = 0; }
                else { self.games.push(Game::new(p)); }
            }
            Act::Play(i) => {
                let g = &self.games[i];
                if self.modo == Modo::Normal {
                    self.modo.run(&format!("am start --user 0 -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -p {}", g.pkg));
                } else {
                    let r = "/data/local/tmp/furo_run.sh";
                    self.modo.run(&format!("cat >{r} <<'FURO_EOF'\n{}\nFURO_EOF\nsetsid sh {r} >/data/local/tmp/furo.log 2>&1 &", g.script()));
                }
                self.msg = "Abrindo...".into();
            }
            _ => if let Some(g) = self.games.get_mut(self.sel) {
                match a {
                    Act::Res(v) => g.escala = v, Act::Fps(v) => g.fps = v, Act::Hz(v) => g.hz = v,
                    Act::Perf => g.perf = !g.perf, Act::Dnd => g.dnd = !g.dnd, Act::Kill => g.matar = !g.matar,
                    Act::Compile => { self.modo.run(&format!("cmd package compile -m speed -f {} >/dev/null 2>&1 &", g.pkg)); self.msg = "Compilando".into(); }
                    _ => {}
                }
            }
        }
        let t: Vec<String> = self.games.iter().map(Game::save).collect();
        let _ = fs::write(self.dir.join("games.txt"), t.join("\n"));
    }
}
