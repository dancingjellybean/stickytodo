use crate::cfg::Cfg;
use chrono::{DateTime, Local};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Memo,
    Todo,
    Event,
}

pub struct Item {
    pub kind: Kind,
    pub list: String,
    pub name: String,
    pub due: Option<DateTime<Local>>,
    pub url: String,
}

/// データ取得層。Google Tasks 等は同じ trait を実装して追加する。
pub trait Fetcher {
    fn fetch(&self, c: &Cfg) -> Result<Vec<Item>, String>;
}

pub struct Trello;

fn has(n: &str, ks: &[String]) -> bool {
    let n = n.to_lowercase();
    ks.iter().any(|k| !k.is_empty() && n.contains(&k.to_lowercase()))
}

impl Fetcher for Trello {
    fn fetch(&self, c: &Cfg) -> Result<Vec<Item>, String> {
        let u = format!(
            "https://api.trello.com/1/boards/{}/lists?cards=open&card_fields=name,due,dueComplete,url&fields=name&key={}&token={}",
            c.board, c.key, c.tok
        );
        let ag: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .into();
        let mut r = ag.get(&u).call().map_err(|e| match e {
            ureq::Error::StatusCode(401) | ureq::Error::StatusCode(403) => {
                "API Key か Token が正しくありません".to_string()
            }
            ureq::Error::StatusCode(400) | ureq::Error::StatusCode(404) => {
                "Board ID が見つかりません".to_string()
            }
            _ => "通信に失敗しました(ネットワーク接続を確認してください)".to_string(),
        })?;
        let t = r.body_mut().read_to_string().map_err(|e| e.to_string())?;
        let v: serde_json::Value = serde_json::from_str(&t).map_err(|e| e.to_string())?;
        let mut out = vec![];
        for l in v.as_array().ok_or("想定外の応答です")? {
            let ln = l["name"].as_str().unwrap_or("");
            if has(ln, &c.done) {
                continue;
            }
            for cd in l["cards"].as_array().into_iter().flatten() {
                if cd["dueComplete"].as_bool() == Some(true) {
                    continue;
                }
                let due = cd["due"]
                    .as_str()
                    .and_then(|d| DateTime::parse_from_rfc3339(d).ok())
                    .map(|d| d.with_timezone(&Local));
                let kind = if has(ln, &c.memo) {
                    Kind::Memo
                } else if due.is_some() || has(ln, &c.event) {
                    Kind::Event
                } else {
                    Kind::Todo
                };
                out.push(Item {
                    kind,
                    list: ln.to_string(),
                    name: cd["name"].as_str().unwrap_or("(無題)").to_string(),
                    due,
                    url: cd["url"].as_str().unwrap_or("https://trello.com").to_string(),
                });
            }
        }
        out.sort_by_key(|i| {
            if i.kind == Kind::Event {
                i.due.map(|d| d.timestamp()).unwrap_or(i64::MAX)
            } else {
                0
            }
        });
        Ok(out)
    }
}
