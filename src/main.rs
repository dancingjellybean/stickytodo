#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]
mod cfg;
mod fetch;
mod render;

use cfg::Cfg;
use chrono::Local;
use fetch::{Fetcher, Item};
use render::{Body, Img, Pen, Rc4};
use std::{
    num::NonZeroU32,
    rc::Rc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{CursorIcon, Fullscreen, Window, WindowId, WindowLevel},
};

enum Ev {
    Done(Result<Vec<Item>, String>),
}

enum Act {
    Btn(usize),
    Url(String),
}

struct App {
    win: Option<Rc<Window>>,
    sf: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    cfg: Cfg,
    items: Vec<Item>,
    status: String,
    scale: f32,
    saved: f32,
    big: bool,
    top: bool,
    bot: bool,
    full: bool,
    head: Img,
    hb: Vec<Rc4>,
    body: Body,
    scroll: i32,
    mx: f64,
    my: f64,
    ctrl: bool,
    busy: bool,
    hand: bool,
    px: EventLoopProxy<Ev>,
    next: Instant,
}

impl App {
    fn redraw(&self) {
        if let Some(w) = &self.win {
            w.request_redraw();
        }
    }

    fn hint(&self) -> String {
        let c = &self.cfg;
        if !c.err.is_empty() {
            return format!("{}\n\n設定ファイル:\n{}", c.err, cfg::path().display());
        }
        if c.key.is_empty() || c.tok.is_empty() || c.board.is_empty() {
            return format!(
                "はじめに設定が必要です。\n\n1. 次のファイルをメモ帳などで開く\n{}\n2. trello_api_key / trello_token / trello_board_id に値を入力して保存\n3. 上の「更新」ボタンを押す",
                cfg::path().display()
            );
        }
        "表示できるカードがありません(ボードが空、または完了済みのみです)。".into()
    }

    fn relayout(&mut self) {
        let Some(win) = self.win.clone() else { return };
        let w = win.inner_size().width as usize;
        if w == 0 {
            return;
        }
        let s = self.scale * win.scale_factor() as f32;
        match Pen::load(&self.cfg.font) {
            Ok(p) => {
                win.set_title("付箋・ToDo・予定");
                let fl = [("更新", self.busy), ("A－", false), ("A＋", false), ("大文字", self.big), ("最前面", self.top), ("背面", self.bot), ("全画面", self.full)];
                let (h, hb) = render::head(&p, w, s, &fl, &self.status);
                self.head = h;
                self.hb = hb;
                self.body = if self.items.is_empty() { render::msg(&p, w, s, &self.hint()) } else { render::body(&p, &self.items, w, s) };
            }
            Err(e) => {
                win.set_title(&e);
                self.head = Img::new(w, 1, 0);
                self.hb.clear();
                self.body = Body::default();
            }
        }
    }

    fn refresh(&mut self) {
        if self.busy {
            return;
        }
        self.cfg = cfg::load();
        let c = self.cfg.clone();
        if c.key.is_empty() || c.tok.is_empty() || c.board.is_empty() || !c.err.is_empty() {
            self.items.clear();
            self.status = "設定が未入力です".into();
        } else {
            self.busy = true;
            self.status = "取得中…".into();
            let px = self.px.clone();
            std::thread::spawn(move || {
                let _ = px.send_event(Ev::Done(fetch::Trello.fetch(&c)));
            });
        }
        self.relayout();
        self.redraw();
    }

    fn level(&self) {
        if let Some(w) = &self.win {
            w.set_window_level(if self.top {
                WindowLevel::AlwaysOnTop
            } else if self.bot {
                WindowLevel::AlwaysOnBottom
            } else {
                WindowLevel::Normal
            });
        }
    }

    fn zoom(&mut self, f: f32) {
        self.scale = (self.scale * f).clamp(0.5, 5.0);
        self.relayout();
        self.redraw();
    }

    fn btn(&mut self, i: usize) {
        match i {
            0 => return self.refresh(),
            1 => return self.zoom(1.0 / 1.15),
            2 => return self.zoom(1.15),
            3 => {
                if self.big {
                    self.scale = self.saved;
                } else {
                    self.saved = self.scale;
                    self.scale = self.cfg.big;
                }
                self.big = !self.big;
            }
            4 => {
                self.top = !self.top;
                self.bot = false;
                self.level();
            }
            5 => {
                self.bot = !self.bot;
                self.top = false;
                self.level();
            }
            _ => {
                self.full = !self.full;
                if let Some(w) = &self.win {
                    w.set_fullscreen(self.full.then(|| Fullscreen::Borderless(None)));
                }
            }
        }
        self.relayout();
        self.redraw();
    }

    fn hit(&self) -> Option<Act> {
        let (x, y) = (self.mx as i32, self.my as i32);
        let inr = |r: &Rc4, x: i32, y: i32| x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3;
        if y < self.head.h as i32 {
            return self.hb.iter().position(|r| inr(r, x, y)).map(Act::Btn);
        }
        let by = y - self.head.h as i32 + self.scroll;
        self.body.hits.iter().find(|h| inr(&(h.0, h.1, h.2, h.3), x, by)).map(|h| Act::Url(h.4.clone()))
    }

    fn scr(&mut self, d: i32) {
        self.scroll = self.scroll.saturating_add(d);
        self.redraw();
    }

    fn paint(&mut self) {
        let (Some(win), Some(sf)) = (self.win.as_ref(), self.sf.as_mut()) else { return };
        let sz = win.inner_size();
        let (w, h) = (sz.width as usize, sz.height as usize);
        let (Some(nw), Some(nh)) = (NonZeroU32::new(w as u32), NonZeroU32::new(h as u32)) else { return };
        if sf.resize(nw, nh).is_err() {
            return;
        }
        let Ok(mut buf) = sf.buffer_mut() else { return };
        buf.fill(0x14171C);
        let hh = self.head.h.min(h);
        let n = self.head.w.min(w);
        for y in 0..hh {
            buf[y * w..y * w + n].copy_from_slice(&self.head.px[y * self.head.w..y * self.head.w + n]);
        }
        let vis = h - hh;
        let total = self.body.img.h;
        let maxs = (total as i32 - vis as i32).max(0);
        self.scroll = self.scroll.clamp(0, maxs);
        let n = self.body.img.w.min(w);
        for y in 0..vis {
            let sy = y + self.scroll as usize;
            if sy >= total {
                break;
            }
            let bw = self.body.img.w;
            buf[(hh + y) * w..(hh + y) * w + n].copy_from_slice(&self.body.img.px[sy * bw..sy * bw + n]);
        }
        if maxs > 0 && w > 8 {
            let th = (vis * vis / total).max(24).min(vis);
            let ty = hh + (self.scroll as usize * (vis - th)) / maxs as usize;
            for y in ty..ty + th {
                for x in w - 6..w - 2 {
                    buf[y * w + x] = 0x6B7280;
                }
            }
        }
        let _ = buf.present();
    }
}

impl ApplicationHandler<Ev> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() {
            return;
        }
        let attr = Window::default_attributes()
            .with_title("付箋・ToDo・予定")
            .with_inner_size(LogicalSize::new(960.0, 640.0))
            .with_window_level(if self.top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
        let w = Rc::new(el.create_window(attr).expect("window"));
        let cx = softbuffer::Context::new(w.clone()).expect("ctx");
        self.sf = Some(softbuffer::Surface::new(&cx, w.clone()).expect("surface"));
        self.win = Some(w);
        self.refresh();
    }

    fn user_event(&mut self, _: &ActiveEventLoop, e: Ev) {
        let Ev::Done(r) = e;
        self.busy = false;
        match r {
            Ok(v) => {
                self.status = format!("最終更新 {} ・ {}件", Local::now().format("%H:%M:%S"), v.len());
                self.items = v;
            }
            Err(m) => self.status = format!("エラー: {m}"),
        }
        self.relayout();
        self.redraw();
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.cfg.auto_min > 0 {
            if Instant::now() >= self.next {
                self.next = Instant::now() + Duration::from_secs(self.cfg.auto_min * 60);
                self.refresh();
            }
            el.set_control_flow(ControlFlow::WaitUntil(self.next));
        } else {
            el.set_control_flow(ControlFlow::Wait);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let wh = self.win.as_ref().map(|w| w.inner_size().height as i32).unwrap_or(600);
        match e {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => self.paint(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.relayout();
                self.redraw();
            }
            WindowEvent::ModifiersChanged(m) => self.ctrl = m.state().control_key(),
            WindowEvent::CursorMoved { position, .. } => {
                self.mx = position.x;
                self.my = position.y;
                let hand = self.hit().is_some();
                if hand != self.hand {
                    self.hand = hand;
                    if let Some(w) = &self.win {
                        w.set_cursor(if hand { CursorIcon::Pointer } else { CursorIcon::Default });
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => match self.hit() {
                Some(Act::Btn(i)) => self.btn(i),
                Some(Act::Url(u)) => {
                    let _ = open::that(u);
                }
                None => {}
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let (ly, py) = match delta {
                    MouseScrollDelta::LineDelta(_, y) => (y, y * 60.0),
                    MouseScrollDelta::PixelDelta(p) => (p.y as f32, p.y as f32),
                };
                if self.ctrl {
                    self.zoom(if ly > 0.0 { 1.1 } else { 1.0 / 1.1 });
                } else {
                    self.scr(-py as i32);
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => match &event.logical_key {
                Key::Named(NamedKey::F5) => self.refresh(),
                Key::Named(NamedKey::F11) => self.btn(6),
                Key::Named(NamedKey::Escape) => {
                    if self.full {
                        self.btn(6)
                    }
                }
                Key::Named(NamedKey::PageDown) => self.scr(wh * 4 / 5),
                Key::Named(NamedKey::PageUp) => self.scr(-wh * 4 / 5),
                Key::Named(NamedKey::ArrowDown) => self.scr(60),
                Key::Named(NamedKey::ArrowUp) => self.scr(-60),
                Key::Named(NamedKey::Home) => self.scr(i32::MIN / 2),
                Key::Named(NamedKey::End) => self.scr(i32::MAX / 2),
                Key::Character(c) => match c.as_str().to_lowercase().as_str() {
                    "r" => self.refresh(),
                    "+" | ";" | "=" => self.btn(2),
                    "-" => self.btn(1),
                    "0" => {
                        self.scale = self.cfg.scale;
                        self.relayout();
                        self.redraw();
                    }
                    "l" => self.btn(3),
                    "t" => self.btn(4),
                    "b" => self.btn(5),
                    "f" => self.btn(6),
                    _ => {}
                },
                _ => {}
            },
            _ => {}
        }
    }
}

fn main() {
    let el = EventLoop::<Ev>::with_user_event().build().expect("eventloop");
    let cfg = cfg::load();
    let mut app = App {
        win: None,
        sf: None,
        items: vec![],
        status: String::new(),
        scale: cfg.scale,
        saved: cfg.scale,
        big: false,
        top: cfg.top,
        bot: false,
        full: false,
        head: Img::default(),
        hb: vec![],
        body: Body::default(),
        scroll: 0,
        mx: 0.0,
        my: 0.0,
        ctrl: false,
        busy: false,
        hand: false,
        px: el.create_proxy(),
        next: Instant::now() + Duration::from_secs(cfg.auto_min.max(1) * 60),
        cfg,
    };
    el.run_app(&mut app).expect("run");
}
