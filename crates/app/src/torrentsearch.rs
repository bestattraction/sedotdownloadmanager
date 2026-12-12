//! Integrated Torrent Search: Search torrents from public indexers directly within SDM.

use egui::{Color32, Rect, pos2, vec2};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::dialogs::{Outcome, resizable_window};
use crate::winui::{self, BG, ButtonKind, MUTED, TEXT, r, text};

#[derive(Clone, Debug, Deserialize)]
#[allow(dead_code)]
pub struct ApibayItem {
    pub id: String,
    pub name: String,
    pub info_hash: String,
    pub leechers: String,
    pub seeders: String,
    pub num_files: String,
    pub size: String,
    #[serde(default)]
    pub added: String,
    pub category: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BitsearchItem {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub infohash: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub seeders: u32,
    #[serde(default)]
    pub leechers: u32,
    #[serde(default, rename = "createdAt")]
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BitsearchResponse {
    #[serde(default)]
    pub results: Vec<BitsearchItem>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TorrentsCsvItem {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub infohash: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub seeders: u32,
    #[serde(default)]
    pub leechers: u32,
    #[serde(default)]
    pub created_unix: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TorrentsCsvResponse {
    #[serde(default)]
    pub torrents: Vec<TorrentsCsvItem>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EztvItem {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub size_bytes: serde_json::Value,
    #[serde(default)]
    pub seeds: u32,
    #[serde(default)]
    pub peers: u32,
    #[serde(default)]
    pub date_released_unix: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EztvResponse {
    #[serde(default)]
    pub torrents: Vec<EztvItem>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct KnabenHit {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub seeders: u32,
    #[serde(default)]
    pub peers: u32,
    #[serde(default, rename = "liveSeeders")]
    pub live_seeders: Option<u32>,
    #[serde(default, rename = "livePeers")]
    pub live_peers: Option<u32>,
    #[serde(default)]
    pub date: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct KnabenResponse {
    #[serde(default)]
    pub hits: Vec<KnabenHit>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YtsTorrent {
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub quality: String,
    #[serde(default, rename = "type")]
    pub release_type: String,
    #[serde(default)]
    pub video_codec: String,
    #[serde(default)]
    pub seeds: u32,
    #[serde(default)]
    pub peers: u32,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub date_uploaded_unix: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YtsMovie {
    #[serde(default)]
    pub title_long: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub torrents: Vec<YtsTorrent>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YtsData {
    #[serde(default)]
    pub movies: Vec<YtsMovie>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct YtsResponse {
    #[serde(default)]
    pub data: Option<YtsData>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Size,
    Seeds,
    Peers,
    Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

#[derive(Clone, Debug)]
pub struct TorrentSearchResult {
    pub name: String,
    pub info_hash: String,
    pub size: u64,
    pub seeders: u32,
    pub leechers: u32,
    pub added: u64,
}

impl TorrentSearchResult {
    pub fn compare(&self, other: &Self, col: SortColumn, dir: SortDirection) -> std::cmp::Ordering {
        let ord = match col {
            SortColumn::Name => self.name.to_lowercase().cmp(&other.name.to_lowercase()),
            SortColumn::Size => self.size.cmp(&other.size),
            SortColumn::Seeds => self.seeders.cmp(&other.seeders),
            SortColumn::Peers => self.leechers.cmp(&other.leechers),
            SortColumn::Date => self.added.cmp(&other.added),
        };
        match dir {
            SortDirection::Ascending => ord,
            SortDirection::Descending => ord.reverse(),
        }
    }
}

pub fn format_date(secs: u64) -> String {
    if secs == 0 {
        return "-".to_string();
    }
    if let Some(dt) = chrono::DateTime::from_timestamp(secs as i64, 0) {
        dt.format("%Y-%m-%d").to_string()
    } else {
        "-".to_string()
    }
}

pub fn parse_rfc3339_date(s: &str) -> u64 {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.timestamp().max(0) as u64)
        .unwrap_or(0)
}

pub fn parse_rfc2822_date(s: &str) -> u64 {
    chrono::DateTime::parse_from_rfc2822(s)
        .map(|dt| dt.timestamp().max(0) as u64)
        .unwrap_or(0)
}

pub fn parse_size_str(s: &str) -> u64 {
    let s = s.trim();
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.is_empty() {
        return 0;
    }
    let val: f64 = parts[0].parse().unwrap_or(0.0);
    let unit = parts
        .get(1)
        .map(|u| u.to_ascii_uppercase())
        .unwrap_or_default();
    let mult: f64 = match unit.as_str() {
        "B" => 1.0,
        "KIB" | "KB" => 1024.0,
        "MIB" | "MB" => 1024.0 * 1024.0,
        "GIB" | "GB" => 1024.0 * 1024.0 * 1024.0,
        "TIB" | "TB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    (val * mult) as u64
}

pub fn parse_nyaa_rss(xml: &str) -> Vec<TorrentSearchResult> {
    let mut list = Vec::new();
    let opts = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 20_000,
    };
    let Ok(doc) = roxmltree::Document::parse_with_options(xml, opts) else {
        return list;
    };
    for item in doc
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("item"))
    {
        let mut name = String::new();
        let mut hash = String::new();
        let mut seeders = 0u32;
        let mut leechers = 0u32;
        let mut size = 0u64;
        let mut added = 0u64;

        for child in item.children().filter(|c| c.is_element()) {
            let tag = child.tag_name().name().to_ascii_lowercase();
            let text = child.text().unwrap_or("").trim();
            match tag.as_str() {
                "title" => name = text.to_string(),
                "infohash" => hash = text.to_string(),
                "seeders" => seeders = text.parse().unwrap_or(0),
                "leechers" => leechers = text.parse().unwrap_or(0),
                "size" => size = parse_size_str(text),
                "pubdate" => added = parse_rfc2822_date(text),
                _ => {}
            }
        }
        let clean_hash = hash.trim().to_ascii_lowercase();
        if clean_hash.len() == 40 && !name.is_empty() {
            list.push(TorrentSearchResult {
                name,
                info_hash: clean_hash,
                size,
                seeders,
                leechers,
                added,
            });
        }
    }
    list
}

fn build_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36",
        )
        .build()
        .unwrap_or_default()
}

async fn fetch_json<T: serde::de::DeserializeOwned>(
    client: &reqwest::Client,
    url: &str,
) -> Option<T> {
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<T>().await.ok()
}

fn map_bitsearch_items(items: Vec<BitsearchItem>) -> Vec<TorrentSearchResult> {
    let mut results = Vec::new();
    for it in items {
        let hash = it.infohash.trim().to_ascii_lowercase();
        if hash.len() != 40 || it.title.is_empty() {
            continue;
        }
        let added = it
            .created_at
            .as_deref()
            .map(parse_rfc3339_date)
            .unwrap_or(0);
        results.push(TorrentSearchResult {
            name: it.title,
            info_hash: hash,
            size: it.size,
            seeders: it.seeders,
            leechers: it.leechers,
            added,
        });
    }
    results
}

async fn search_apibay(client: &reqwest::Client, query: &str) -> Vec<TorrentSearchResult> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let url = format!("https://apibay.org/q.php?q={encoded}");
    let Some(items) = fetch_json::<Vec<ApibayItem>>(client, &url).await else {
        return Vec::new();
    };

    let mut results = Vec::new();
    for it in items {
        if it.name == "No results returned"
            || it.info_hash == "0000000000000000000000000000000000000000"
        {
            continue;
        }
        let hash = it.info_hash.trim().to_ascii_lowercase();
        if hash.len() == 40 {
            results.push(TorrentSearchResult {
                name: it.name,
                info_hash: hash,
                size: it.size.parse().unwrap_or(0),
                seeders: it.seeders.parse().unwrap_or(0),
                leechers: it.leechers.parse().unwrap_or(0),
                added: it.added.parse().unwrap_or(0),
            });
        }
    }
    results
}

async fn search_bitsearch(client: &reqwest::Client, query: &str) -> Vec<TorrentSearchResult> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let url = format!("https://bitsearch.to/api/v1/search?q={encoded}&limit=100&sort=seeders");
    fetch_json::<BitsearchResponse>(client, &url)
        .await
        .map(|d| map_bitsearch_items(d.results))
        .unwrap_or_default()
}

async fn search_solidtorrents(client: &reqwest::Client, query: &str) -> Vec<TorrentSearchResult> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let url = format!("https://solidtorrents.to/api/v1/search?q={encoded}&sort=seeders");
    fetch_json::<BitsearchResponse>(client, &url)
        .await
        .map(|d| map_bitsearch_items(d.results))
        .unwrap_or_default()
}

async fn search_torrents_csv(client: &reqwest::Client, query: &str) -> Vec<TorrentSearchResult> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let url = format!("https://torrents-csv.com/service/search?q={encoded}&size=100");
    let Some(data) = fetch_json::<TorrentsCsvResponse>(client, &url).await else {
        return Vec::new();
    };

    let mut results = Vec::new();
    for it in data.torrents {
        let hash = it.infohash.trim().to_ascii_lowercase();
        if hash.len() != 40 || it.name.is_empty() {
            continue;
        }
        results.push(TorrentSearchResult {
            name: it.name,
            info_hash: hash,
            size: it.size_bytes,
            seeders: it.seeders,
            leechers: it.leechers,
            added: it.created_unix,
        });
    }
    results
}

pub fn parse_eztv_torrents(data: EztvResponse) -> Vec<TorrentSearchResult> {
    let mut results = Vec::new();
    for it in data.torrents {
        let hash = it.hash.trim().to_ascii_lowercase();
        if hash.len() != 40 || it.title.is_empty() {
            continue;
        }
        let size = match &it.size_bytes {
            serde_json::Value::Number(n) => n.as_u64().unwrap_or(0),
            serde_json::Value::String(s) => s.parse::<u64>().unwrap_or(0),
            _ => 0,
        };
        results.push(TorrentSearchResult {
            name: it.title,
            info_hash: hash,
            size,
            seeders: it.seeds,
            leechers: it.peers,
            added: it.date_released_unix,
        });
    }
    results
}

pub fn matches_query(name: &str, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    // Normalize punctuation/delimiters commonly found in torrent release names to spaces
    let clean_name = name.to_lowercase().replace(
        [
            '.', '_', '-', '+', '[', ']', '(', ')', '{', '}', ':', ';', ',', '!', '?', '\'', '"',
            '/',
        ],
        " ",
    );
    let q_normalized = q.replace(
        [
            '.', '_', '-', '+', '[', ']', '(', ')', '{', '}', ':', ';', ',', '!', '?', '\'', '"',
            '/',
        ],
        " ",
    );
    let tokens: Vec<&str> = q_normalized.split_whitespace().collect();
    if tokens.is_empty() {
        return true;
    }
    tokens.iter().all(|&tok| clean_name.contains(tok))
}

async fn search_eztv(client: &reqwest::Client, query: &str) -> Vec<TorrentSearchResult> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let url = format!("https://eztv.re/api/get-torrents?limit=100&query={encoded}");
    let mut results = fetch_json::<EztvResponse>(client, &url)
        .await
        .map(parse_eztv_torrents)
        .unwrap_or_default();
    results.retain(|it| matches_query(&it.name, query));
    results
}

async fn search_nyaa(client: &reqwest::Client, query: &str) -> Vec<TorrentSearchResult> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let url = format!("https://nyaa.si/?page=rss&q={encoded}&s=seeders&o=desc");
    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => return Vec::new(),
    };
    resp.text()
        .await
        .map(|xml| parse_nyaa_rss(&xml))
        .unwrap_or_default()
}

pub fn parse_knaben_hits(data: KnabenResponse) -> Vec<TorrentSearchResult> {
    let mut results = Vec::new();
    for it in data.hits {
        let hash = it.hash.trim().to_ascii_lowercase();
        if hash.len() != 40 || it.title.is_empty() {
            continue;
        }
        let seeders = it.live_seeders.unwrap_or(it.seeders).max(it.seeders);
        let leechers = it.live_peers.unwrap_or(it.peers).max(it.peers);
        let added = it.date.as_deref().map(parse_rfc3339_date).unwrap_or(0);
        results.push(TorrentSearchResult {
            name: it.title,
            info_hash: hash,
            size: it.bytes,
            seeders,
            leechers,
            added,
        });
    }
    results
}

async fn search_knaben(client: &reqwest::Client, query: &str) -> Vec<TorrentSearchResult> {
    let body = serde_json::json!({
        "search_field": "title",
        "query": query,
        "order_by": "seeders",
        "order_direction": "desc",
        "size": 100,
        "hide_unsafe": true,
    });
    let Ok(resp) = client
        .post("https://api.knaben.org/v1")
        .json(&body)
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    resp.json::<KnabenResponse>()
        .await
        .map(parse_knaben_hits)
        .unwrap_or_default()
}

pub fn parse_yts_response(resp: YtsResponse) -> Vec<TorrentSearchResult> {
    let mut results = Vec::new();
    let Some(data) = resp.data else {
        return results;
    };
    for movie in data.movies {
        let base = if movie.title_long.trim().is_empty() {
            movie.title.trim()
        } else {
            movie.title_long.trim()
        };
        if base.is_empty() {
            continue;
        }
        for t in movie.torrents {
            let hash = t.hash.trim().to_ascii_lowercase();
            if hash.len() != 40 {
                continue;
            }
            let tags: Vec<&str> = [
                t.quality.trim(),
                t.release_type.trim(),
                t.video_codec.trim(),
            ]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
            let name = if tags.is_empty() {
                format!("{base} [YTS]")
            } else {
                format!("{base} [{}] [YTS]", tags.join(" "))
            };
            results.push(TorrentSearchResult {
                name,
                info_hash: hash,
                size: t.size_bytes,
                seeders: t.seeds,
                leechers: t.peers,
                added: t.date_uploaded_unix,
            });
        }
    }
    results
}

async fn search_yts(client: &reqwest::Client, query: &str) -> Vec<TorrentSearchResult> {
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    for base in [
        "https://movies-api.accel.li/api/v2/list_movies.json",
        "https://yts.lt/api/v2/list_movies.json",
    ] {
        let url = format!("{base}?query_term={encoded}&limit=50&sort_by=seeds");
        if let Some(resp) = fetch_json::<YtsResponse>(client, &url).await {
            let parsed = parse_yts_response(resp);
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    Vec::new()
}

pub struct TorrentSearch {
    pub query: String,
    pub searching: Arc<AtomicBool>,
    pub status_text: Arc<Mutex<String>>,
    pub results: Arc<Mutex<Vec<TorrentSearchResult>>>,
    pub selected: Option<usize>,
    pub focused: bool,
    pub scroll_offset: f32,
    pub sort_col: SortColumn,
    pub sort_dir: SortDirection,
    pub col_widths: [f32; 4],
}

impl Default for TorrentSearch {
    fn default() -> Self {
        Self::new(None)
    }
}

impl TorrentSearch {
    pub fn new(initial: Option<String>) -> Self {
        Self {
            query: initial.unwrap_or_default(),
            searching: Arc::new(AtomicBool::new(false)),
            status_text: Arc::new(Mutex::new(String::new())),
            results: Arc::new(Mutex::new(Vec::new())),
            selected: None,
            focused: false,
            scroll_offset: 0.0,
            sort_col: SortColumn::Seeds,
            sort_dir: SortDirection::Descending,
            col_widths: [380.0, 90.0, 75.0, 75.0],
        }
    }

    pub fn apply_sort(&mut self) {
        let col = self.sort_col;
        let dir = self.sort_dir;
        let mut list = self.results.lock().unwrap();
        list.sort_by(|a, b| a.compare(b, col, dir));
    }

    pub fn toggle_sort(&mut self, col: SortColumn) {
        if self.sort_col == col {
            self.sort_dir = match self.sort_dir {
                SortDirection::Ascending => SortDirection::Descending,
                SortDirection::Descending => SortDirection::Ascending,
            };
        } else {
            self.sort_col = col;
            self.sort_dir = match col {
                SortColumn::Name => SortDirection::Ascending,
                _ => SortDirection::Descending,
            };
        }
        self.apply_sort();
    }

    pub fn search(&mut self, rt: &tokio::runtime::Handle, ctx: egui::Context) {
        let q = self.query.trim().to_owned();
        if q.is_empty() {
            return;
        }
        self.searching.store(true, Ordering::Relaxed);
        *self.status_text.lock().unwrap() =
            crate::i18n::t("Searching public indexers...").to_owned();
        self.selected = None;
        self.results.lock().unwrap().clear();
        let results_cell = self.results.clone();
        let searching_cell = self.searching.clone();
        let status_cell = self.status_text.clone();
        let sort_col = self.sort_col;
        let sort_dir = self.sort_dir;

        rt.spawn(async move {
            let client = build_client();

            let (r_apibay, r_bitsearch, r_nyaa, r_torrents_csv, r_solid, r_eztv, r_knaben, r_yts) = tokio::join!(
                search_apibay(&client, &q),
                search_bitsearch(&client, &q),
                search_nyaa(&client, &q),
                search_torrents_csv(&client, &q),
                search_solidtorrents(&client, &q),
                search_eztv(&client, &q),
                search_knaben(&client, &q),
                search_yts(&client, &q),
            );

            let mut map: HashMap<String, TorrentSearchResult> = HashMap::new();

            for it in r_apibay
                .into_iter()
                .chain(r_bitsearch)
                .chain(r_nyaa)
                .chain(r_torrents_csv)
                .chain(r_solid)
                .chain(r_eztv)
                .chain(r_knaben)
                .chain(r_yts)
            {
                if !matches_query(&it.name, &q) {
                    continue;
                }
                let key = it.info_hash.to_ascii_lowercase();
                if key.len() != 40 || key == "0000000000000000000000000000000000000000" {
                    continue;
                }
                match map.get_mut(&key) {
                    Some(existing) => {
                        if it.seeders > existing.seeders {
                            existing.seeders = it.seeders;
                            existing.leechers = it.leechers;
                        }
                        if existing.size == 0 && it.size > 0 {
                            existing.size = it.size;
                        }
                        if existing.added == 0 && it.added > 0 {
                            existing.added = it.added;
                        }
                    }
                    None => {
                        map.insert(key, it);
                    }
                }
            }

            let mut list: Vec<TorrentSearchResult> = map.into_values().collect();
            list.sort_by(|a, b| a.compare(b, sort_col, sort_dir));

            let count = list.len();
            *results_cell.lock().unwrap() = list;
            searching_cell.store(false, Ordering::Relaxed);
            *status_cell.lock().unwrap() = if count == 0 {
                crate::i18n::t("No torrents found").to_owned()
            } else {
                format!(
                    "{} {}",
                    count,
                    crate::i18n::tn(count as u64, "result found", "results found")
                )
            };
            ctx.request_repaint();
        });
    }

    pub fn show(&mut self, ctx: &egui::Context, rt: &tokio::runtime::Handle) -> Outcome<String> {
        let mut download_magnet = None;

        resizable_window(
            ctx,
            "torrent-search",
            "Torrent Search",
            [780.0, 520.0],
            [680.0, 440.0],
            true,
            BG(),
            |ui, o, client_size| {
                let p = ui.painter().clone();
                let is_searching = self.searching.load(Ordering::Relaxed);
                let can_search = !self.query.trim().is_empty() && !is_searching;
                let cur_w = client_size[0];
                let cur_h = client_size[1];

                // Search bar input & button
                let search_btn_w = 100.0;
                let edit_w = (cur_w - 14.0 * 2.0 - search_btn_w - 8.0).max(180.0);

                let edit = winui::edit(
                    ui,
                    r(o, 14.0, 14.0, edit_w, 24.0),
                    &mut self.query,
                    !is_searching,
                    false,
                );
                if !self.focused {
                    edit.request_focus();
                    self.focused = true;
                }

                // Search button
                let enter = edit.has_focus()
                    && winui::enter_pressed(ui)
                    && winui::take_key(ui, egui::Key::Enter);
                let btn = winui::button(
                    ui,
                    r(o, 14.0 + edit_w + 8.0, 14.0, search_btn_w, 24.0),
                    if is_searching {
                        crate::i18n::mark("Searching...")
                    } else {
                        crate::i18n::mark("Search")
                    },
                    if can_search {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                    None,
                )
                .clicked();

                if (btn || enter) && can_search {
                    self.search(rt, ui.ctx().clone());
                }

                // Update search status text
                let items = self.results.lock().unwrap().clone();
                let status_str = self.status_text.lock().unwrap().clone();
                text(&p, o.x + 14.0, o.y + 57.0, &status_str, MUTED());

                // Sort By Toolbar (Explicit buttons on the right side)
                let sort_right_x = cur_w - 14.0;
                let btn_w = 76.0;
                let btn_gap = 6.0;
                let date_x = sort_right_x - btn_w;
                let peers_x = date_x - btn_gap - btn_w;
                let seeds_x = peers_x - btn_gap - btn_w;
                let size_x = seeds_x - btn_gap - btn_w;
                let name_x = size_x - btn_gap - btn_w;
                let sort_label_x = name_x - 55.0;

                let arrow = |dir: SortDirection| {
                    if dir == SortDirection::Ascending {
                        " ▲"
                    } else {
                        " ▼"
                    }
                };

                let col_kind = |target: SortColumn, current: SortColumn| {
                    if target == current {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Normal
                    }
                };

                if sort_label_x > o.x + 160.0 {
                    let sort_label = crate::i18n::t("Sort by:");
                    text(&p, sort_label_x, o.y + 57.0, sort_label, MUTED());
                }

                let sort_name_btn = format!(
                    "Name{}",
                    if self.sort_col == SortColumn::Name {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );
                if winui::button(
                    ui,
                    Rect::from_min_size(pos2(name_x, o.y + 44.0), vec2(btn_w, 22.0)),
                    &sort_name_btn,
                    col_kind(SortColumn::Name, self.sort_col),
                    false,
                    None,
                )
                .clicked()
                {
                    self.toggle_sort(SortColumn::Name);
                }

                let sort_size_btn = format!(
                    "Size{}",
                    if self.sort_col == SortColumn::Size {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );
                if winui::button(
                    ui,
                    Rect::from_min_size(pos2(size_x, o.y + 44.0), vec2(btn_w, 22.0)),
                    &sort_size_btn,
                    col_kind(SortColumn::Size, self.sort_col),
                    false,
                    None,
                )
                .clicked()
                {
                    self.toggle_sort(SortColumn::Size);
                }

                let sort_seeds_btn = format!(
                    "Seeds{}",
                    if self.sort_col == SortColumn::Seeds {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );
                if winui::button(
                    ui,
                    Rect::from_min_size(pos2(seeds_x, o.y + 44.0), vec2(btn_w, 22.0)),
                    &sort_seeds_btn,
                    col_kind(SortColumn::Seeds, self.sort_col),
                    false,
                    None,
                )
                .clicked()
                {
                    self.toggle_sort(SortColumn::Seeds);
                }

                let sort_peers_btn = format!(
                    "Peers{}",
                    if self.sort_col == SortColumn::Peers {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );
                if winui::button(
                    ui,
                    Rect::from_min_size(pos2(peers_x, o.y + 44.0), vec2(btn_w, 22.0)),
                    &sort_peers_btn,
                    col_kind(SortColumn::Peers, self.sort_col),
                    false,
                    None,
                )
                .clicked()
                {
                    self.toggle_sort(SortColumn::Peers);
                }

                let sort_date_btn = format!(
                    "Date{}",
                    if self.sort_col == SortColumn::Date {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );
                if winui::button(
                    ui,
                    Rect::from_min_size(pos2(date_x, o.y + 44.0), vec2(btn_w, 22.0)),
                    &sort_date_btn,
                    col_kind(SortColumn::Date, self.sort_col),
                    false,
                    None,
                )
                .clicked()
                {
                    self.toggle_sort(SortColumn::Date);
                }

                // Table outer container
                let table_w = (cur_w - 28.0).max(100.0);
                let table_h = (cur_h - 124.0).max(100.0);
                let table_rect =
                    Rect::from_min_size(pos2(o.x + 14.0, o.y + 72.0), vec2(table_w, table_h));
                winui::solid(&p, table_rect, winui::FIELD_EDGE());
                let header_h = 24.0;
                let head_rect =
                    Rect::from_min_size(table_rect.min, vec2(table_rect.width(), header_h));
                p.rect_filled(head_rect, 0.0, winui::LIST_HEADER());

                let row_h = 22.0;
                let visible_rows = ((table_rect.height() - header_h) / row_h).floor() as usize;
                let total_rows = items.len();
                let has_vbar = total_rows > visible_rows;
                let vbar_w = if has_vbar {
                    crate::scrollbar::THICK
                } else {
                    0.0
                };

                // Column boundary calculations
                let x0 = table_rect.min.x;
                let x1 = x0 + self.col_widths[0];
                let x2 = x1 + self.col_widths[1];
                let x3 = x2 + self.col_widths[2];
                let x4 = x3 + self.col_widths[3];
                let x_end = table_rect.max.x - vbar_w;

                // Drag handles between columns
                for i in 0..4 {
                    let div_x = match i {
                        0 => x1,
                        1 => x2,
                        2 => x3,
                        3 => x4,
                        _ => unreachable!(),
                    };
                    let div_rect = Rect::from_min_max(
                        pos2(div_x - 4.0, table_rect.min.y),
                        pos2(div_x + 4.0, table_rect.max.y),
                    );
                    let div_resp = ui.allocate_rect(div_rect, egui::Sense::click_and_drag());
                    if div_resp.hovered() || div_resp.dragged() {
                        ui.output_mut(|o| o.cursor_icon = egui::CursorIcon::ResizeColumn);
                    }
                    if div_resp.dragged() {
                        let delta = div_resp.drag_delta().x;
                        let min_w = if i == 0 {
                            140.0
                        } else if i == 1 {
                            60.0
                        } else {
                            50.0
                        };
                        let max_w = if i == 0 {
                            (table_rect.width() - vbar_w) - 240.0
                        } else {
                            240.0
                        };
                        self.col_widths[i] = (self.col_widths[i] + delta).clamp(min_w, max_w);
                    }
                    // Divider line in the header
                    p.line_segment(
                        [
                            pos2(div_x, table_rect.min.y + 3.0),
                            pos2(div_x, table_rect.min.y + header_h - 3.0),
                        ],
                        egui::Stroke::new(1.0, winui::MUTED().linear_multiply(0.4)),
                    );
                }

                // Interactive column headers (clicking to sort)
                let col_name_rect = Rect::from_min_max(
                    pos2(x0, table_rect.min.y),
                    pos2(x1, table_rect.min.y + header_h),
                );
                let col_size_rect = Rect::from_min_max(
                    pos2(x1, table_rect.min.y),
                    pos2(x2, table_rect.min.y + header_h),
                );
                let col_seeds_rect = Rect::from_min_max(
                    pos2(x2, table_rect.min.y),
                    pos2(x3, table_rect.min.y + header_h),
                );
                let col_peers_rect = Rect::from_min_max(
                    pos2(x3, table_rect.min.y),
                    pos2(x4, table_rect.min.y + header_h),
                );
                let col_date_rect = Rect::from_min_max(
                    pos2(x4, table_rect.min.y),
                    pos2(x_end, table_rect.min.y + header_h),
                );

                if ui
                    .allocate_rect(col_name_rect, egui::Sense::click())
                    .clicked()
                {
                    self.toggle_sort(SortColumn::Name);
                }
                if ui
                    .allocate_rect(col_size_rect, egui::Sense::click())
                    .clicked()
                {
                    self.toggle_sort(SortColumn::Size);
                }
                if ui
                    .allocate_rect(col_seeds_rect, egui::Sense::click())
                    .clicked()
                {
                    self.toggle_sort(SortColumn::Seeds);
                }
                if ui
                    .allocate_rect(col_peers_rect, egui::Sense::click())
                    .clicked()
                {
                    self.toggle_sort(SortColumn::Peers);
                }
                if ui
                    .allocate_rect(col_date_rect, egui::Sense::click())
                    .clicked()
                {
                    self.toggle_sort(SortColumn::Date);
                }

                // Column header labels with indicators
                let name_hdr = format!(
                    "{} {}",
                    crate::i18n::t("Name"),
                    if self.sort_col == SortColumn::Name {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );
                let size_hdr = format!(
                    "{} {}",
                    crate::i18n::t("Size"),
                    if self.sort_col == SortColumn::Size {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );
                let seeds_hdr = format!(
                    "{} {}",
                    crate::i18n::t("Seeds"),
                    if self.sort_col == SortColumn::Seeds {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );
                let peers_hdr = format!(
                    "{} {}",
                    crate::i18n::t("Peers"),
                    if self.sort_col == SortColumn::Peers {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );
                let date_hdr = format!(
                    "{} {}",
                    crate::i18n::t("Date"),
                    if self.sort_col == SortColumn::Date {
                        arrow(self.sort_dir)
                    } else {
                        ""
                    }
                );

                winui::text_fit(&p, x0 + 8.0, o.y + 88.0, &name_hdr, TEXT(), x1 - 4.0);
                winui::text_fit(&p, x1 + 8.0, o.y + 88.0, &size_hdr, TEXT(), x2 - 4.0);
                winui::text_fit(
                    &p,
                    x2 + 8.0,
                    o.y + 88.0,
                    &seeds_hdr,
                    Color32::from_rgb(0, 180, 0),
                    x3 - 4.0,
                );
                winui::text_fit(
                    &p,
                    x3 + 8.0,
                    o.y + 88.0,
                    &peers_hdr,
                    Color32::from_rgb(60, 140, 220),
                    x4 - 4.0,
                );
                winui::text_fit(&p, x4 + 8.0, o.y + 88.0, &date_hdr, TEXT(), x_end - 4.0);

                // Scrollable rows
                let max_scroll = (total_rows.saturating_sub(visible_rows) as f32 * row_h).max(0.0);

                // Handle mouse scroll
                if ui.rect_contains_pointer(table_rect) {
                    let dy = ui.input(|i| i.smooth_scroll_delta.y);
                    if dy != 0.0 {
                        self.scroll_offset = (self.scroll_offset - dy * 0.5).clamp(0.0, max_scroll);
                    }
                }

                let first_idx = (self.scroll_offset / row_h).floor() as usize;
                let last_idx = (first_idx + visible_rows + 2).min(total_rows);

                let body_rect = Rect::from_min_size(
                    pos2(table_rect.min.x, table_rect.min.y + header_h),
                    vec2(table_rect.width(), table_rect.height() - header_h),
                );
                p.rect_filled(body_rect, 0.0, winui::FIELD());

                let mut double_clicked = false;
                for i in first_idx..last_idx {
                    if let Some(item) = items.get(i) {
                        let y = body_rect.min.y + (i as f32 * row_h - self.scroll_offset);
                        if y + row_h <= body_rect.min.y || y >= body_rect.max.y {
                            continue;
                        }
                        let row_rc = Rect::from_min_size(
                            pos2(body_rect.min.x, y),
                            vec2(body_rect.width() - vbar_w, row_h),
                        );
                        let is_sel = self.selected == Some(i);

                        let mut resp = ui.allocate_rect(row_rc, egui::Sense::click());
                        if resp.clicked() {
                            self.selected = Some(i);
                        }
                        if resp.double_clicked() {
                            self.selected = Some(i);
                            double_clicked = true;
                        }

                        if is_sel {
                            p.rect_filled(row_rc, 0.0, winui::SELECTION());
                        }

                        let text_color = if is_sel {
                            winui::SELECTION_TEXT()
                        } else {
                            TEXT()
                        };
                        let seeds_color = if is_sel {
                            winui::SELECTION_TEXT()
                        } else {
                            Color32::from_rgb(0, 180, 0)
                        };
                        let peers_color = if is_sel {
                            winui::SELECTION_TEXT()
                        } else {
                            Color32::from_rgb(60, 140, 220)
                        };
                        let (name_rc, is_cut) = winui::text_fit(
                            &p,
                            x0 + 8.0,
                            y + 16.0,
                            &item.name,
                            text_color,
                            x1 - 8.0,
                        );
                        if is_cut {
                            winui::full_on_hover(ui, name_rc, ("torrent-name", i), &item.name);
                            resp = resp.on_hover_text(&item.name);
                        }
                        winui::text_fit(
                            &p,
                            x1 + 8.0,
                            y + 16.0,
                            &crate::model::size(item.size),
                            text_color,
                            x2 - 8.0,
                        );
                        winui::text_fit(
                            &p,
                            x2 + 8.0,
                            y + 16.0,
                            &item.seeders.to_string(),
                            seeds_color,
                            x3 - 8.0,
                        );
                        winui::text_fit(
                            &p,
                            x3 + 8.0,
                            y + 16.0,
                            &item.leechers.to_string(),
                            peers_color,
                            x4 - 8.0,
                        );
                        winui::text_fit(
                            &p,
                            x4 + 8.0,
                            y + 16.0,
                            &format_date(item.added),
                            text_color,
                            x_end - 8.0,
                        );
                    }
                }

                if has_vbar {
                    let bar_rect = Rect::from_min_max(
                        pos2(
                            table_rect.max.x - crate::scrollbar::THICK,
                            table_rect.min.y + header_h,
                        ),
                        pos2(table_rect.max.x, table_rect.max.y),
                    );
                    let mut bar_pos = self.scroll_offset / row_h;
                    if crate::scrollbar::bar(
                        ui,
                        egui::Id::unique("torrent-search-vbar"),
                        bar_rect,
                        true,
                        total_rows as f32,
                        visible_rows as f32,
                        1.0,
                        &mut bar_pos,
                    ) {
                        self.scroll_offset = (bar_pos * row_h).clamp(0.0, max_scroll);
                    }
                }

                // Bottom Action buttons
                let has_sel = self.selected.is_some_and(|idx| idx < items.len());
                let btn_y = cur_h - 38.0;

                text(
                    &p,
                    o.x + 14.0,
                    o.y + btn_y + 17.0,
                    crate::i18n::t("Drag table columns or window edges to resize"),
                    MUTED(),
                );

                let close_w = 100.0;
                let dl_w = 110.0;
                let copy_w = 120.0;
                let close_x = cur_w - 14.0 - close_w;
                let dl_x = close_x - 10.0 - dl_w;
                let copy_x = dl_x - 10.0 - copy_w;

                let copy_magnet = winui::button(
                    ui,
                    Rect::from_min_size(pos2(o.x + copy_x, o.y + btn_y), vec2(copy_w, 26.0)),
                    crate::i18n::mark("Copy Magnet"),
                    if has_sel {
                        ButtonKind::Normal
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                    None,
                )
                .clicked();

                let download = winui::button(
                    ui,
                    Rect::from_min_size(pos2(o.x + dl_x, o.y + btn_y), vec2(dl_w, 26.0)),
                    crate::i18n::mark("Download"),
                    if has_sel {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                    None,
                )
                .clicked();

                let close = winui::button(
                    ui,
                    Rect::from_min_size(pos2(o.x + close_x, o.y + btn_y), vec2(close_w, 26.0)),
                    crate::i18n::mark("Close"),
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();

                if let Some(item) = self.selected.and_then(|sel| items.get(sel)) {
                    let dn: String =
                        url::form_urlencoded::byte_serialize(item.name.as_bytes()).collect();
                    let base_magnet = format!("magnet:?xt=urn:btih:{}&dn={dn}", item.info_hash);
                    let full_magnet = mdm_torrent::trackers::append_to_magnet(
                        &base_magnet,
                        &crate::torrents::current_public_trackers(),
                    );
                    if copy_magnet {
                        ui.ctx().copy_text(full_magnet.clone());
                    }
                    if download || double_clicked {
                        download_magnet = Some(full_magnet);
                    }
                }

                if winui::escape_pressed(ui) || close {
                    Outcome::Closed
                } else if let Some(mag) = download_magnet.take() {
                    Outcome::Done(mag)
                } else {
                    Outcome::Open
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_size_str() {
        assert_eq!(parse_size_str("500 B"), 500);
        assert_eq!(parse_size_str("1.5 KiB"), (1.5 * 1024.0) as u64);
        assert_eq!(
            parse_size_str("686.8 MiB"),
            (686.8 * 1024.0 * 1024.0) as u64
        );
        assert_eq!(
            parse_size_str("1.5 GiB"),
            (1.5 * 1024.0 * 1024.0 * 1024.0) as u64
        );
    }

    #[test]
    fn test_parse_nyaa_rss() {
        let sample = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:nyaa="https://nyaa.si/xmlns/nyaa">
  <channel>
    <title>Nyaa</title>
    <item>
      <title>[Test] Sample Anime 1080p</title>
      <nyaa:infoHash>f5df914b05b9e0760d621f2f3d55e08b1ecc8082</nyaa:infoHash>
      <nyaa:seeders>123</nyaa:seeders>
      <nyaa:leechers>45</nyaa:leechers>
      <nyaa:size>1.5 GiB</nyaa:size>
      <pubDate>Mon, 16 Nov 2026 09:18:49 -0000</pubDate>
    </item>
  </channel>
</rss>"#;
        let items = parse_nyaa_rss(sample);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "[Test] Sample Anime 1080p");
        assert_eq!(
            items[0].info_hash,
            "f5df914b05b9e0760d621f2f3d55e08b1ecc8082"
        );
        assert_eq!(items[0].seeders, 123);
        assert_eq!(items[0].leechers, 45);
        assert_eq!(items[0].size, (1.5 * 1024.0 * 1024.0 * 1024.0) as u64);
        assert!(items[0].added > 0);
    }

    #[test]
    fn test_torrent_search_compare() {
        let r1 = TorrentSearchResult {
            name: "Anime A".into(),
            info_hash: "1111111111111111111111111111111111111111".into(),
            size: 1000,
            seeders: 50,
            leechers: 10,
            added: 100,
        };
        let r2 = TorrentSearchResult {
            name: "Anime B".into(),
            info_hash: "2222222222222222222222222222222222222222".into(),
            size: 2000,
            seeders: 10,
            leechers: 5,
            added: 200,
        };
        assert_eq!(
            r1.compare(&r2, SortColumn::Seeds, SortDirection::Descending),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            r1.compare(&r2, SortColumn::Size, SortDirection::Descending),
            std::cmp::Ordering::Greater
        );
    }

    #[test]
    fn test_parse_eztv_json() {
        let json_str = r#"{
            "torrents": [
                {
                    "title": "House of the Dragon S02E08 1080p EZTV",
                    "hash": "abcdef1234567890abcdef1234567890abcdef12",
                    "size_bytes": "123456789",
                    "seeds": 150,
                    "peers": 80,
                    "date_released_unix": 1720000000
                }
            ]
        }"#;
        let resp: EztvResponse = serde_json::from_str(json_str).unwrap();
        let items = parse_eztv_torrents(resp);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "House of the Dragon S02E08 1080p EZTV");
        assert_eq!(
            items[0].info_hash,
            "abcdef1234567890abcdef1234567890abcdef12"
        );
        assert_eq!(items[0].size, 123456789);
        assert_eq!(items[0].seeders, 150);
        assert_eq!(items[0].leechers, 80);
        assert_eq!(items[0].added, 1720000000);
    }

    #[test]
    fn test_matches_query() {
        assert!(matches_query("Overgeared - 01 [1080p].mkv", "overgeared"));
        assert!(matches_query(
            "Overgeared.S01E02.1080p.WEB-DL",
            "overgeared 1080p"
        ));
        assert!(!matches_query(
            "Greys.Anatomy.S18E01.720p.HDTV",
            "overgeared"
        ));
        assert!(matches_query(
            "[Blender Foundation] Big Buck Bunny - Open Movie",
            "blender open movie"
        ));
        assert!(!matches_query("Tears of Steel", "big buck bunny"));
        assert!(matches_query("Any Torrent Name", ""));
    }

    #[test]
    fn test_parse_knaben_json() {
        let json_str = r#"{
            "hits": [
                {
                    "title": "ubuntu-26.04-desktop-amd64.iso",
                    "hash": "DAFC8C076CA2F3ED376EEAE7C76A0D6BE2415C45",
                    "bytes": 6517612871,
                    "seeders": 110,
                    "peers": 56,
                    "liveSeeders": 116,
                    "livePeers": 72,
                    "date": "2026-04-25T15:35:00+00:00"
                }
            ]
        }"#;
        let resp: KnabenResponse = serde_json::from_str(json_str).unwrap();
        let items = parse_knaben_hits(resp);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "ubuntu-26.04-desktop-amd64.iso");
        assert_eq!(
            items[0].info_hash,
            "dafc8c076ca2f3ed376eeae7c76a0d6be2415c45"
        );
        assert_eq!(items[0].size, 6517612871);
        assert_eq!(items[0].seeders, 116);
        assert_eq!(items[0].leechers, 72);
        assert!(items[0].added > 0);
    }

    #[test]
    fn test_parse_yts_json() {
        let json_str = r#"{
            "data": {
                "movies": [
                    {
                        "title_long": "Matrix: Generation (2024)",
                        "title": "Matrix: Generation",
                        "torrents": [
                            {
                                "hash": "F998565DEB6A3E33E3F0AD40E3C8D62ED386F07A",
                                "quality": "1080p",
                                "type": "web",
                                "video_codec": "x264",
                                "seeds": 8,
                                "peers": 2,
                                "size_bytes": 948174848,
                                "date_uploaded_unix": 1705961949
                            }
                        ]
                    }
                ]
            }
        }"#;
        let resp: YtsResponse = serde_json::from_str(json_str).unwrap();
        let items = parse_yts_response(resp);
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].name,
            "Matrix: Generation (2024) [1080p web x264] [YTS]"
        );
        assert_eq!(
            items[0].info_hash,
            "f998565deb6a3e33e3f0ad40e3c8d62ed386f07a"
        );
        assert_eq!(items[0].size, 948174848);
        assert_eq!(items[0].seeders, 8);
        assert_eq!(items[0].leechers, 2);
        assert_eq!(items[0].added, 1705961949);
    }
}
