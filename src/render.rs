use crate::fetch::{Item, Kind};
use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use chrono::{Datelike, Local, Timelike};
use std::sync::OnceLock;

pub type Hit = (i32, i32, i32, i32, String);
pub type Rc4 = (i32, i32, i32, i32);

const BG: u32 = 0x14171C;
const HBG: u32 = 0x1B1F27;
const MAXH: usize = 8000;

#[derive(Default)]
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}

#[derive(Default)]
pub struct Body {
    pub img: Img,
    pub hits: Vec<Hit>,
}

impl Img {
    pub fn new(w: usize, h: usize, c: u32) -> Img {
        Img { w, h, px: vec![c; w * h] }
    }
    pub fn blend(&mut self, x: i32, y: i32, c: u32, a: u32) {
        let a = a.min(255);
        if a == 0 || x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return;
        }
        let i = y as usize * self.w + x as usize;
        let d = self.px[i];
        let m = |s: u32, d: u32| (s * a + d * (255 - a)) / 255;
        self.px[i] = (m(c >> 16 & 255, d >> 16 & 255) << 16)
            | (m(c >> 8 & 255, d >> 8 & 255) << 8)
            | m(c & 255, d & 255);
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: u32) {
        let (x0, y0, x1, y1) = (x as i32, y as i32, (x + w) as i32, (y + h) as i32);
        for yy in y0.max(0)..y1.min(self.h as i32) {
            let dy = (yy - y0).min(y1 - 1 - yy) as f32;
            let ins = (if dy < r { r - (r * r - (r - dy) * (r - dy)).max(0.0).sqrt() } else { 0.0 }) as i32;
            for xx in (x0 + ins).max(0)..(x1 - ins).min(self.w as i32) {
                self.px[yy as usize * self.w + xx as usize] = c;
            }
        }
    }
}

pub struct Pen {
    f: FontVec,
}

static FP: OnceLock<String> = OnceLock::new();

fn ok(d: Vec<u8>) -> Option<FontVec> {
    let f = FontVec::try_from_vec_and_index(d, 0).ok()?;
    (f.glyph_id('あ').0 != 0).then_some(f)
}

fn scan(d: &str, out: &mut Vec<String>, depth: u8) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let s = p.to_string_lossy().to_string();
        if p.is_dir() {
            if depth < 4 {
                scan(&s, out, depth + 1);
            }
        } else {
            let l = s.to_lowercase();
            let ext = l.ends_with(".ttc") || l.ends_with(".ttf") || l.ends_with(".otf");
            if ext && ["cjk", "gothic", "jp", "ipa", "takao", "vl", "mincho"].iter().any(|k| l.contains(k)) {
                out.push(s);
            }
        }
    }
}

impl Pen {
    /// 日本語フォントはOS標準を実行時に探す(バイナリに同梱しない=小型・低メモリ)
    pub fn load(user: &str) -> Result<Pen, String> {
        if let Some(p) = FP.get() {
            if let Some(f) = std::fs::read(p).ok().and_then(ok) {
                return Ok(Pen { f });
            }
        }
        let mut c: Vec<String> = vec![];
        if !user.is_empty() {
            c.push(user.into());
        }
        let win = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into());
        for f in ["YuGothM.ttc", "YuGothR.ttc", "meiryo.ttc", "msgothic.ttc"] {
            c.push(format!("{win}/Fonts/{f}"));
        }
        for f in [
            "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/Library/Fonts/Arial Unicode.ttf",
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        ] {
            c.push(f.into());
        }
        for d in ["/usr/share/fonts", "/usr/local/share/fonts"] {
            scan(d, &mut c, 0);
        }
        if let Ok(h) = std::env::var("HOME") {
            scan(&format!("{h}/.fonts"), &mut c, 0);
            scan(&format!("{h}/.local/share/fonts"), &mut c, 0);
        }
        for p in c {
            if let Some(f) = std::fs::read(&p).ok().and_then(ok) {
                let _ = FP.set(p);
                return Ok(Pen { f });
            }
        }
        Err("日本語フォントが見つかりません。config.json の font_path にフォントファイル(.ttc/.ttf/.otf)のパスを指定してください".into())
    }
    fn sc(&self, sz: f32) -> PxScale {
        self.f.pt_to_px_scale(sz).unwrap_or(PxScale::from(sz))
    }
    fn adv(&self, ch: char, sz: f32) -> f32 {
        self.f.as_scaled(self.sc(sz)).h_advance(self.f.glyph_id(ch))
    }
    pub fn width(&self, s: &str, sz: f32) -> f32 {
        s.chars().map(|c| self.adv(c, sz)).sum()
    }
    /// 行 top/高さ lh の中で文字を縦中央に置く基準線
    fn base(&self, sz: f32, top: f32, lh: f32) -> f32 {
        let sf = self.f.as_scaled(self.sc(sz));
        top + (lh - sf.height()) / 2.0 + sf.ascent()
    }
    fn draw(&self, im: &mut Img, x: f32, base: f32, sz: f32, col: u32, s: &str) {
        let sc = self.sc(sz);
        let sf = self.f.as_scaled(sc);
        let mut cx = x;
        for ch in s.chars() {
            let id = self.f.glyph_id(ch);
            if let Some(o) = self.f.outline_glyph(id.with_scale_and_position(sc, point(cx, base))) {
                let b = o.px_bounds();
                o.draw(|gx, gy, c| im.blend(b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32, col, (c * 255.0) as u32));
            }
            cx += sf.h_advance(id);
        }
    }
    pub fn wrap(&self, s: &str, sz: f32, maxw: f32, maxl: usize) -> Vec<String> {
        let (mut out, mut cur, mut w, mut cut) = (vec![], String::new(), 0.0f32, false);
        for ch in s.chars() {
            if ch == '\r' {
                continue;
            }
            if out.len() >= maxl {
                cut = true;
                break;
            }
            if ch == '\n' {
                out.push(std::mem::take(&mut cur));
                w = 0.0;
                continue;
            }
            let a = self.adv(ch, sz);
            if w + a > maxw && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
                w = 0.0;
                if out.len() >= maxl {
                    cut = true;
                    break;
                }
            }
            cur.push(ch);
            w += a;
        }
        if !cur.is_empty() && !cut {
            out.push(cur);
        }
        if cut {
            if let Some(l) = out.last_mut() {
                l.pop();
                l.push('…');
            }
        }
        if out.is_empty() {
            out.push(String::new());
        }
        out
    }
}

struct Card {
    lines: Vec<String>,
    meta: String,
    h: f32,
    url: String,
    k: usize,
    od: u8,
}

const WD: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];

pub fn head(p: &Pen, w: usize, s: f32, labels: &[(&str, bool)], status: &str) -> (Img, Vec<Rc4>) {
    let (sz, pad) = (16.0 * s, 8.0 * s);
    let bh = sz * 2.0;
    let mut pos = vec![];
    let (mut x, mut y) = (pad, pad);
    for (t, _) in labels {
        let bw = p.width(t, sz) + sz * 1.6;
        if x + bw > w as f32 - pad && x > pad {
            x = pad;
            y += bh + pad;
        }
        pos.push((x, y, bw));
        x += bw + pad;
    }
    let ys = y + bh + pad;
    let lh = sz * 1.3;
    let st = p.wrap(status, sz * 0.9, w as f32 - pad * 2.0, 2);
    let mut im = Img::new(w, (ys + st.len() as f32 * lh + pad * 0.5).ceil() as usize, HBG);
    let mut rc = vec![];
    for ((t, on), (x, y, bw)) in labels.iter().zip(pos) {
        im.rect(x, y, bw, bh, 6.0 * s, if *on { 0x3B6FB6 } else { 0x3A4250 });
        p.draw(&mut im, x + (bw - p.width(t, sz)) / 2.0, p.base(sz, y, bh), sz, 0xF2F4F8, t);
        rc.push((x as i32, y as i32, bw as i32, bh as i32));
    }
    let col = if status.starts_with("エラー") { 0xFF7B7B } else { 0xB8C0CC };
    for (i, l) in st.iter().enumerate() {
        p.draw(&mut im, pad, p.base(sz * 0.9, ys + i as f32 * lh, lh), sz * 0.9, col, l);
    }
    (im, rc)
}

pub fn msg(p: &Pen, w: usize, s: f32, text: &str) -> Body {
    let (sz, pad) = (18.0 * s, 16.0 * s);
    let lh = sz * 1.5;
    let ls = p.wrap(text, sz, w as f32 - pad * 2.0, 200);
    let mut im = Img::new(w, (pad * 2.0 + ls.len() as f32 * lh) as usize, BG);
    for (i, l) in ls.iter().enumerate() {
        p.draw(&mut im, pad, p.base(sz, pad + i as f32 * lh, lh), sz, 0xD8DEE9, l);
    }
    Body { img: im, hits: vec![] }
}

pub fn body(p: &Pen, items: &[Item], w: usize, s: f32) -> Body {
    let sz = 18.0 * s;
    let (lh, ms) = (sz * 1.4, sz * 0.68);
    let mlh = ms * 1.5;
    let (pad, ip, gap) = (12.0 * s, 10.0 * s, 8.0 * s);
    let cols = ((w as f32 / (320.0 * s)) as usize).clamp(1, 3);
    let cw = (w as f32 - pad * (cols as f32 + 1.0)) / cols as f32;
    let now = Local::now();
    let mut secs: [Vec<Card>; 3] = [vec![], vec![], vec![]];
    for it in items {
        let k = match it.kind {
            Kind::Memo => 0,
            Kind::Todo => 1,
            Kind::Event => 2,
        };
        let lines = p.wrap(&it.name, sz, cw - ip * 2.0, 5);
        let (mut meta, mut od) = (it.list.clone(), 0u8);
        if let Some(d) = it.due {
            meta = format!(
                "{}/{}({}) {:02}:{:02} ・ {}",
                d.month(),
                d.day(),
                WD[d.weekday().num_days_from_sunday() as usize],
                d.hour(),
                d.minute(),
                it.list
            );
            od = if d < now { 2 } else if d.date_naive() == now.date_naive() { 1 } else { 0 };
        }
        let meta = p.wrap(&meta, ms, cw - ip * 2.0, 1).remove(0);
        let h = ip * 2.0 + lines.len() as f32 * lh + mlh + gap;
        secs[k].push(Card { lines, meta, h, url: it.url.clone(), k, od });
    }
    let hh = sz * 1.9;
    let sec_h = |c: &Vec<Card>| hh + if c.is_empty() { lh + gap } else { c.iter().map(|x| x.h).sum() } + pad;
    let mut col_h = vec![pad; cols];
    let mut sc = [0usize; 3];
    for i in 0..3 {
        let c = (0..cols).min_by(|a, b| col_h[*a].total_cmp(&col_h[*b])).unwrap();
        sc[i] = c;
        col_h[c] += sec_h(&secs[i]);
    }
    let total = col_h.iter().cloned().fold(0.0, f32::max);
    let mut im = Img::new(w, (total.ceil() as usize).clamp(1, MAXH), BG);
    let mut hits = vec![];
    let mut cy = vec![pad; cols];
    let names = ["付箋", "ToDo", "予定"];
    let acc = [0xF4E285, 0x88C0D0, 0x81A1C1];
    for i in 0..3 {
        let c = sc[i];
        let x0 = pad + c as f32 * (cw + pad);
        let mut y = cy[c];
        let t = format!("{} {}", names[i], secs[i].len());
        p.draw(&mut im, x0, p.base(sz * 1.1, y, hh - 4.0 * s), sz * 1.1, acc[i], &t);
        im.rect(x0, y + hh - 3.0 * s, cw, 2.0 * s, 0.0, acc[i]);
        y += hh;
        if secs[i].is_empty() {
            p.draw(&mut im, x0, p.base(sz, y, lh), sz, 0x6B7280, "なし");
            y += lh + gap;
        }
        for cd in &secs[i] {
            let (bg, tx, mt, e1, e2) = match cd.k {
                0 => (0xF4E285, 0x33300F, 0x6B6224, 0xC0392B, 0xA05A00),
                1 => (0x2E3440, 0xECEFF4, 0x9AA5B8, 0xFF7B7B, 0xFFC857),
                _ => (0x1F3B57, 0xE8F1FA, 0x8FB4D8, 0xFF7B7B, 0xFFC857),
            };
            im.rect(x0, y, cw, cd.h - gap, 6.0 * s, bg);
            for (j, l) in cd.lines.iter().enumerate() {
                p.draw(&mut im, x0 + ip, p.base(sz, y + ip + j as f32 * lh, lh), sz, tx, l);
            }
            let mc = match cd.od {
                2 => e1,
                1 => e2,
                _ => mt,
            };
            let my = y + ip + cd.lines.len() as f32 * lh;
            p.draw(&mut im, x0 + ip, p.base(ms, my, mlh), ms, mc, &cd.meta);
            hits.push((x0 as i32, y as i32, cw as i32, (cd.h - gap) as i32, cd.url.clone()));
            y += cd.h;
        }
        cy[c] = y + pad;
    }
    Body { img: im, hits }
}

#[cfg(test)]
mod t {
    use super::*;
    use crate::fetch::Item;
    use std::io::Write;

    #[test]
    fn snap() {
        let p = Pen::load("").expect("font");
        let now = Local::now();
        let mk = |k, l: &str, n: &str, d: i64| Item {
            kind: k,
            list: l.into(),
            name: n.into(),
            due: (d != 0).then(|| now + chrono::Duration::hours(d)),
            url: "https://trello.com/c/x".into(),
        };
        let it = vec![
            mk(Kind::Memo, "付箋", "牛乳と卵を買う。ついでに電池も(単3×4)", 0),
            mk(Kind::Memo, "メモ", "Wi-Fiパスワードは冷蔵庫の裏", 0),
            mk(Kind::Todo, "今週", "請求書を送る。長いタイトルのテストです。折り返しと省略が正しく動くか確認するための非常に長いカード名がここに入ります。さらに続きます。もっと続きます。まだまだ続きます。", 0),
            mk(Kind::Todo, "今週", "Review PR #42", 0),
            mk(Kind::Event, "予定", "歯医者", -3),
            mk(Kind::Event, "予定", "チーム定例", 2),
            mk(Kind::Event, "予定", "旅行の手配", 72),
        ];
        let sz = if let Ok(v) = std::env::var("W") { v.parse().unwrap() } else { 1100 };
        let (h, _) = head(&p, sz, 1.0, &[("更新", false), ("A－", false), ("A＋", false), ("大文字", true), ("最前面", false), ("背面", false), ("全画面", false)], "最終更新 12:00:00 ・ 7件");
        let b = body(&p, &it, sz, 1.0);
        assert!(b.hits.len() == 7);
        if let Ok(path) = std::env::var("SNAP") {
            let mut f = std::fs::File::create(path).unwrap();
            write!(f, "P6\n{} {}\n255\n", sz, h.h + b.img.h).unwrap();
            for im in [&h, &b.img] {
                for c in &im.px {
                    f.write_all(&[(c >> 16) as u8, (c >> 8) as u8, *c as u8]).unwrap();
                }
            }
        }
    }
}
