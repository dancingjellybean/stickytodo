use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Clone, Default)]
pub struct Cfg {
    pub key: String,
    pub tok: String,
    pub board: String,
    pub font: String,
    pub scale: f32,
    pub big: f32,
    pub auto_min: u64,
    pub memo: Vec<String>,
    pub event: Vec<String>,
    pub done: Vec<String>,
    pub top: bool,
    pub err: String,
}

pub fn path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("config.json")))
        .unwrap_or_else(|| "config.json".into())
}

fn sv(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}

fn lv(v: &Value, k: &str, d: &[&str]) -> Vec<String> {
    v[k].as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_else(|| d.iter().map(|s| s.to_string()).collect())
}

pub fn load() -> Cfg {
    let p = path();
    let mut err = String::new();
    let v: Value = match std::fs::read_to_string(&p) {
        Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}')).unwrap_or_else(|_| {
            err = "config.json の書式が正しくありません(引用符やカンマを確認してください)".into();
            Value::Null
        }),
        Err(_) => {
            let t = json!({
                "_説明": "Trello の API Key / Token / Board ID を入力して保存し、アプリの「更新」を押してください",
                "trello_api_key": "",
                "trello_token": "",
                "trello_board_id": "",
                "scale": 1.0,
                "big_scale": 2.0,
                "auto_refresh_min": 0,
                "always_on_top": false,
                "font_path": "",
                "memo_lists": ["付箋", "メモ", "Memo", "Note", "Sticky"],
                "event_lists": ["予定", "スケジュール", "Schedule", "Event"],
                "done_lists": ["完了", "Done", "済"]
            });
            let _ = std::fs::write(&p, serde_json::to_string_pretty(&t).unwrap());
            t
        }
    };
    Cfg {
        key: sv(&v, "trello_api_key"),
        tok: sv(&v, "trello_token"),
        board: sv(&v, "trello_board_id"),
        font: sv(&v, "font_path"),
        scale: v["scale"].as_f64().unwrap_or(1.0).clamp(0.5, 5.0) as f32,
        big: v["big_scale"].as_f64().unwrap_or(2.0).clamp(0.5, 5.0) as f32,
        auto_min: v["auto_refresh_min"].as_u64().unwrap_or(0),
        memo: lv(&v, "memo_lists", &["付箋", "メモ", "Memo", "Note", "Sticky"]),
        event: lv(&v, "event_lists", &["予定", "スケジュール", "Schedule", "Event"]),
        done: lv(&v, "done_lists", &["完了", "Done", "済"]),
        top: v["always_on_top"].as_bool().unwrap_or(false),
        err,
    }
}
