//! The release form, scene naming, and generating a release on disk.

use crate::config::Config;
use crate::scan::{Format, Scan};
use crate::skl::{self, TrackRow, Values};
use crate::text::{self, Case};
use chrono::Local;
use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::{ItemKey, Tag, TagType};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const SOURCES: &[&str] = &[
    "CD", "WEB", "VINYL", "DVD", "BLURAY", "CDR", "CDM", "CDS", "MCD", "TAPE", "SAT", "CABLE", "DAB", "FM", "LINE",
    "SBD", "AUD", "DVB", "HDTV", "STREAM", "Flash",
];
pub const ADDITIONS: &[&str] = &[
    "CDA", "CDS", "CDM", "CDEP", "CDR", "MCD", "EP", "LP", "VLS", "Vinyl", "DVD", "DVDA", "Bootleg", "Promo",
    "Remastered", "Reissue", "Retail", "Ltd", "Advance", "Demo", "Split", "Single", "Live",
];
pub const SPECIALS: &[&str] = &[
    "", "Deluxe Edition", "Limited Edition", "Special Edition", "Expanded Edition", "Remastered", "Snippet", "OST",
    "MAG",
];
pub const FLAGS: &[&str] = &["PROPER", "REPACK", "TRACKFIX", "READNFO", "DIRFIX", "NFOFIX", "CUEFIX", "PROOFFIX"];
pub const TYPES: &[&str] = &["Album", "Single", "EP", "Compilation", "Soundtrack", "Live", "Mixtape", "Bootleg", "Demo"];

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct TrackEdit {
    pub artist: String,
    pub title: String,
}

/// Everything the user fills in for one release.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ReleaseInfo {
    pub artist: String,
    pub album: String,
    pub year: String,
    pub genre: String,
    pub style: String,
    pub label: String,
    pub catno: String,
    pub catno_in_name: bool,
    pub catno_in_album_tag: bool,
    pub source: String,
    /// Two-letter code; "EN" is not added to the name.
    pub language: String,
    pub country: String,
    pub additions: Vec<String>,
    pub special: String,
    pub flags: Vec<String>,
    /// Internal release ("-GRP_INT").
    pub internal: bool,
    pub release_type: String,
    /// Liveset date (yyyy-mm-dd); replaces the year in the release name.
    pub live_date: String,
    pub release_date: String,
    pub street_date: String,
    pub url2: String,
    pub notes: String,
    pub comment: String,
    /// Manually edited release name; empty = generated.
    pub name_override: String,
    pub tracks: Vec<TrackEdit>,
}

impl Default for ReleaseInfo {
    fn default() -> Self {
        Self {
            artist: String::new(),
            album: String::new(),
            year: String::new(),
            genre: String::new(),
            style: String::new(),
            label: String::new(),
            catno: String::new(),
            catno_in_name: false,
            catno_in_album_tag: false,
            source: "CD".into(),
            language: "EN".into(),
            country: String::new(),
            additions: vec![],
            special: String::new(),
            flags: vec![],
            internal: false,
            release_type: "Album".into(),
            live_date: String::new(),
            release_date: Local::now().format("%Y-%m-%d").to_string(),
            street_date: String::new(),
            url2: String::new(),
            notes: String::new(),
            comment: String::new(),
            name_override: String::new(),
            tracks: vec![],
        }
    }
}

impl ReleaseInfo {
    /// Fill the form from a scan (tags, folder name).
    pub fn from_scan(sc: &Scan, cfg: &Config) -> Self {
        let g = &sc.guess;
        let mut r = Self {
            artist: g.artist.clone(),
            album: g.album.clone(),
            year: if g.year.is_empty() { Local::now().format("%Y").to_string() } else { g.year.clone() },
            genre: g.genre.clone(),
            label: g.label.clone(),
            catno: g.catno.clone(),
            ..Default::default()
        };
        r.tracks = sc
            .tracks
            .iter()
            .map(|t| TrackEdit {
                artist: if t.artist.is_empty() { r.artist.clone() } else { t.artist.clone() },
                title: t.title.clone(),
            })
            .collect();
        if cfg.tag_case != Case::AsTyped {
            for t in &mut r.tracks {
                t.title = cfg.tag_case.apply(&t.title);
                t.artist = cfg.tag_case.apply(&t.artist);
            }
        }
        r
    }

    pub fn is_various(&self) -> bool {
        let a = self.artist.trim().to_lowercase();
        a == "va" || a == "various" || a == "various artists"
    }
}

/// All names derived from the form.
#[derive(Debug, Clone, Default)]
pub struct Names {
    /// Release / folder name, e.g. "Artist-Album-WEB-2014-GRP".
    pub release: String,
    /// Base for nfo/sfv/m3u/jpg without extension, e.g. "00-artist-album-web-2014-grp".
    pub meta_base: String,
    /// New file name per track (same order as scan.tracks), relative to its folder.
    pub tracks: Vec<String>,
    /// New cover names (same order as scan.covers).
    pub covers: Vec<String>,
    pub warnings: Vec<String>,
}

fn field(s: &str, case: Case, cfg: &Config) -> String {
    text::scene_field(&case.apply(s.trim()), &cfg.replacements)
}

fn year_or_date(r: &ReleaseInfo, cfg: &Config) -> String {
    if let Some(d) = crate::dates::parse_date(&r.live_date) {
        crate::dates::format_date(d, &cfg.live_date_format)
    } else {
        r.year.trim().to_string()
    }
}

/// The release name, without the manual override.
pub fn generated_release_name(r: &ReleaseInfo, cd_count: u32, cfg: &Config) -> String {
    let case = cfg.dir_case;
    let mut parts: Vec<String> = Vec::new();
    let special = r.special.trim();
    let ost_like = special.eq_ignore_ascii_case("OST") || special.eq_ignore_ascii_case("MAG");
    if ost_like {
        parts.push(special.to_uppercase());
    }
    let artist = field(&r.artist, case, cfg);
    let mut album = field(&r.album, case, cfg);
    if !special.is_empty() && !ost_like {
        album = format!("{album}_({})", field(special, case, cfg));
    }
    if ost_like && !artist.is_empty() {
        // OST-Artist--Title-...
        parts.push(format!("{artist}-"));
    } else if !artist.is_empty() {
        parts.push(artist);
    }
    if !album.is_empty() {
        parts.push(album);
    }
    if r.catno_in_name && !r.catno.trim().is_empty() {
        parts.push(format!("({})", text::scene_field(r.catno.trim(), &cfg.replacements)));
    }
    if cd_count > 1 {
        parts.push(format!("{cd_count}CD"));
    }
    for a in &r.additions {
        let a = text::scene_field(a.trim(), &cfg.replacements);
        if !a.is_empty() {
            parts.push(a);
        }
    }
    let lang = r.language.trim().to_uppercase();
    if !lang.is_empty() && lang != "EN" {
        parts.push(lang);
    }
    let src = r.source.trim();
    if !src.is_empty() && !src.eq_ignore_ascii_case("CD") {
        parts.push(text::scene_field(src, &cfg.replacements).to_uppercase());
    }
    for f in &r.flags {
        parts.push(f.trim().to_uppercase());
    }
    let y = year_or_date(r, cfg);
    if !y.is_empty() {
        parts.push(y);
    }
    let mut grp = text::scene_field(cfg.group.trim(), &[]);
    if r.internal && !grp.is_empty() {
        grp.push_str("_INT");
    }
    if !grp.is_empty() {
        parts.push(grp);
    }
    parts.join("-").replace("---", "--")
}

pub fn release_name(r: &ReleaseInfo, cd_count: u32, cfg: &Config) -> String {
    if r.name_override.trim().is_empty() {
        generated_release_name(r, cd_count, cfg)
    } else {
        // a hand-edited name is kept, except for characters scene names cannot hold
        r.name_override
            .trim()
            .split('-')
            .map(|p| text::scene_field(p, &cfg.replacements))
            .collect::<Vec<_>>()
            .join("-")
    }
}

fn group_suffix(cfg: &Config, r: &ReleaseInfo) -> String {
    let g = text::scene_field(cfg.group.trim(), &[]);
    if g.is_empty() {
        return String::new();
    }
    if r.internal { format!("-{g}_INT") } else { format!("-{g}") }
}

/// Cover kind from the old file name: front, back, cd, inlay, inside ...
fn cover_kind(p: &Path, used: &mut HashMap<String, u32>) -> String {
    let n = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut kind = ["front", "back", "inlay", "inside", "booklet", "cd", "disc", "tray", "sticker", "obi"]
        .iter()
        .find(|k| n.contains(*k))
        .map(|k| k.to_string())
        .unwrap_or_else(|| "cover".into());
    if kind == "disc" {
        kind = "cd".into();
    }
    let c = used.entry(kind.clone()).or_insert(0);
    *c += 1;
    if *c > 1 { format!("{kind}{c}") } else { kind }
}

pub fn compute_names(sc: &Scan, r: &ReleaseInfo, cfg: &Config) -> Names {
    let cd_count = sc.cd_count();
    let release = release_name(r, cd_count, cfg);
    let mut warnings = Vec::new();
    let gsuf = group_suffix(cfg, r);

    // meta base: release name without the group, "00-" in front, then the group again (optional)
    let without_group = if !gsuf.is_empty() && release.to_lowercase().ends_with(&gsuf.to_lowercase()) {
        release[..release.len() - gsuf.len()].to_string()
    } else {
        release.clone()
    };
    let meta_core = format!("00-{}", cfg.meta_case.apply(&without_group));
    let meta_grp = if cfg.group_on_meta { cfg.meta_case.apply(&gsuf) } else { String::new() };
    let meta_base = format!("{meta_core}{meta_grp}");

    let file_grp = if cfg.group_on_files { cfg.file_case.apply(&gsuf) } else { String::new() };
    let flat_multi = cd_count > 1 && sc.cd_dirs.is_empty();
    let max_on_cd = (1..=cd_count).map(|c| sc.tracks_on(c).count()).max().unwrap_or(0);
    let width = if max_on_cd > 99 { 3 } else { 2 };
    let various = r.is_various();
    let tracks: Vec<String> = sc
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let edit = r.tracks.get(i).cloned().unwrap_or_default();
            let num = if flat_multi {
                format!("{}{:0w$}", t.cd, t.number, w = width)
            } else {
                format!("{:0w$}", t.number, w = width)
            };
            let artist = if edit.artist.trim().is_empty() { r.artist.clone() } else { edit.artist.clone() };
            let mut parts = vec![num];
            if cfg.artist_in_filenames || various {
                parts.push(field(&artist, cfg.file_case, cfg));
            }
            parts.push(field(&edit.title, cfg.file_case, cfg));
            let stem = parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
            format!("{stem}{file_grp}.{}", t.format.ext())
        })
        .collect();

    let mut used = HashMap::new();
    let covers: Vec<String> = sc
        .covers
        .iter()
        .map(|p| format!("{meta_core}-{}{meta_grp}.jpg", cover_kind(p, &mut used)))
        .collect();

    for n in tracks.iter().chain(covers.iter()).chain(std::iter::once(&release)) {
        if cfg.filename_limit > 0 && n.len() > cfg.filename_limit {
            warnings.push(format!("name longer than {} chars: {n}", cfg.filename_limit));
        }
    }
    if cfg.meta_name_limit > 0 && meta_base.len() + 4 > cfg.meta_name_limit {
        warnings.push(format!("nfo/sfv/m3u name longer than {} chars", cfg.meta_name_limit));
    }
    let mut seen = std::collections::HashSet::new();
    for (i, n) in tracks.iter().enumerate() {
        let dir = sc.tracks[i].path.parent().map(Path::to_path_buf);
        if !seen.insert((dir, n.to_lowercase())) {
            warnings.push(format!("two tracks get the same name: {n}"));
        }
    }
    if r.artist.trim().is_empty() {
        warnings.push("artist is empty".into());
    }
    if r.album.trim().is_empty() {
        warnings.push("album is empty".into());
    }
    if r.year.trim().is_empty() && r.live_date.trim().is_empty() {
        warnings.push("year is empty".into());
    }
    if sc.tracks.iter().any(|t| t.format == Format::Flac) && r.genre.trim().is_empty() {
        warnings.push("FLAC releases need a genre".into());
    }
    Names { release, meta_base, tracks, covers, warnings }
}

// ---------------------------------------------------------------- nfo values

fn dec(v: f64, places: usize, cfg: &Config) -> String {
    format!("{v:.places$}").replace('.', &cfg.decimal_separator)
}

fn size_mb(bytes: u64) -> f64 {
    bytes as f64 / 1024.0 / 1024.0
}

fn bitrate_string(sc: &Scan, cfg: &Config) -> String {
    let secs: f64 = sc.tracks.iter().map(|t| t.secs).sum();
    let unit = if cfg.space_before_kbps { " kbps" } else { "kbps" };
    if sc.tracks.is_empty() {
        return String::new();
    }
    let first = sc.tracks[0].kbps;
    let all_same = sc.tracks.iter().all(|t| t.kbps == first && !t.vbr);
    if all_same {
        return format!("{first}{unit}");
    }
    let avg = if secs > 0.0 {
        sc.tracks.iter().map(|t| t.kbps as f64 * t.secs).sum::<f64>() / secs
    } else {
        first as f64
    };
    let vbr = sc.tracks.iter().any(|t| t.vbr);
    let pre = if vbr && !cfg.vbr_string.is_empty() { format!("{} ", cfg.vbr_string) } else { String::new() };
    let tag = if vbr && cfg.vbr_string.is_empty() { " VBR" } else { "" };
    format!("{pre}{:.0}{unit}{tag}", avg)
}

fn date_field(s: &str, cfg: &Config) -> String {
    match crate::dates::parse_date(s) {
        Some(d) => crate::dates::format_date(d, &cfg.date_format),
        None => s.trim().to_string(),
    }
}

/// Track name as shown in the nfo tracklist.
pub fn nfo_track_name(r: &ReleaseInfo, i: usize, cfg: &Config) -> String {
    let e = r.tracks.get(i).cloned().unwrap_or_default();
    let title = cfg.tag_case.apply(&e.title);
    let artist = cfg.tag_case.apply(&e.artist);
    let show_artist = r.is_various() || (!artist.trim().is_empty() && !artist.trim().eq_ignore_ascii_case(r.artist.trim()));
    if show_artist { format!("{artist}{}{title}", cfg.track_separator) } else { title }
}

pub struct NfoText {
    pub text: String,
    pub unknown_tags: Vec<String>,
}

pub fn load_skl(cfg: &Config) -> String {
    if !cfg.skl.trim().is_empty()
        && let Ok(b) = std::fs::read(cfg.skl.trim()) {
            return text::cp437_decode(&b);
        }
    text::cp437_decode(GENERIC_SKL)
}

pub static GENERIC_SKL: &[u8] = include_bytes!("../assets/generic.skl");

pub fn render_nfo(sc: &Scan, r: &ReleaseInfo, names: &Names, cfg: &Config, counter: u64, skl_text: &str) -> NfoText {
    let t = &cfg.replacements;
    let a = |s: &str| text::nfo_safe(s, t);
    let lz = cfg.time_leading_zero;
    let total_secs: u64 = sc.tracks.iter().map(|t| t.secs.round() as u64).sum();
    let total_bytes: u64 = sc.tracks.iter().map(|t| t.size).sum();
    let cds = sc.cd_count();
    let cd_secs: Vec<u64> =
        (1..=cds).map(|c| sc.tracks_on(c).map(|t| t.secs.round() as u64).sum()).collect();
    let mb = size_mb(total_bytes);

    let mut v: Values = HashMap::new();
    let release_display = names.release.clone();
    v.insert("Release", release_display.clone());
    v.insert("Releasenc", release_display.clone());
    v.insert("RName", release_display);
    v.insert("Artist", a(&cfg.tag_case.apply(&r.artist)));
    v.insert("Album", a(&cfg.tag_case.apply(&r.album)));
    let mut albwthadd = cfg.tag_case.apply(&r.album);
    if !r.special.trim().is_empty() {
        albwthadd = format!("{albwthadd} ({})", r.special.trim());
    }
    if !r.additions.is_empty() {
        albwthadd = format!("{albwthadd} ({})", r.additions.join(", "));
    }
    v.insert("Albwthadd", a(&albwthadd));
    v.insert("Url", a(&cfg.url));
    v.insert("CntUrl", a(&cfg.url));
    v.insert("2ndUrl", a(&r.url2));
    v.insert("Rip", a(&cfg.ripper));
    v.insert("Sup", a(&cfg.supplier));
    v.insert("Grab", a(&cfg.grabber));
    v.insert("Genre", a(&r.genre));
    v.insert("Style", a(if r.style.is_empty() { &r.genre } else { &r.style }));
    v.insert("Subgenre", a(&r.style));
    v.insert("Rdate", date_field(&r.release_date, cfg));
    v.insert("Sdate", date_field(&r.street_date, cfg));
    v.insert("Ldate", date_field(&r.live_date, cfg));
    v.insert("Year", r.year.clone());
    v.insert("Y", r.year.clone());
    let enc = sc
        .tracks
        .iter()
        .find_map(|t| t.encoder.clone())
        .unwrap_or_else(|| match sc.tracks.first().map(|t| t.format) {
            Some(Format::Flac) => "FLAC".into(),
            _ => cfg.encoder.clone(),
        });
    v.insert("Enc", a(&enc));
    let first = sc.tracks.first();
    v.insert("Br", match first.map(|t| t.format) {
        Some(Format::Flac) => {
            let bits = first.and_then(|t| t.bit_depth).unwrap_or(16);
            let avg = bitrate_string(sc, cfg);
            format!("{bits}bit / {avg}")
        }
        _ => bitrate_string(sc, cfg),
    });
    let hz = first.map(|t| t.sample_rate).unwrap_or(0);
    v.insert("Hz", dec(hz as f64 / 1000.0, 1, cfg));
    v.insert("10Hz", hz.to_string());
    v.insert("Mode", first.map(|t| t.mode.clone()).unwrap_or_default());
    v.insert("Tn", sc.tracks.len().to_string());
    v.insert(
        "Sn",
        (1..=cds).map(|c| sc.tracks_on(c).count().to_string()).collect::<Vec<_>>().join(" / "),
    );
    v.insert("Cpti", cd_secs.iter().map(|s| text::fmt_mmss(*s, lz)).collect::<Vec<_>>().join(" / "));
    v.insert("hhhCpti", cd_secs.iter().map(|s| text::fmt_hhmmss(*s)).collect::<Vec<_>>().join(" / "));
    v.insert("hhLCpti", cd_secs.iter().map(|s| text::fmt_hhmmss(*s)).collect::<Vec<_>>().join(" / "));
    v.insert("Tpti", text::fmt_mmss(total_secs, lz));
    v.insert("Tpti#", text::fmt_mmss(total_secs, lz));
    v.insert("hhhTpti", text::fmt_hhmmss(total_secs));
    v.insert("hhLTpti", text::fmt_hhmmss(total_secs));
    v.insert("Company", a(&r.label));
    v.insert(
        "Size",
        if mb >= 1024.0 { format!("{} GB", dec(mb / 1024.0, 2, cfg)) } else { format!("{} MB", dec(mb, 2, cfg)) },
    );
    v.insert("Size#", dec(mb, 2, cfg));
    v.insert("Language", r.language.clone());
    v.insert("Country", a(&r.country));
    v.insert("Format", first.map(|t| t.format.name().to_string()).unwrap_or_default());
    v.insert("Typ", r.release_type.clone());
    v.insert("Type", r.release_type.clone());
    v.insert("Source", r.source.clone());
    v.insert("Catnr", a(&r.catno));
    v.insert("Rc", counter.to_string());
    v.insert("Rnotes", a(&r.notes));
    v.insert("Gnews", a(&cfg.group_news));
    v.insert("Comment", a(&r.comment));
    v.insert("Bm", String::new());
    v.insert("Fullrelease", String::new());
    v.insert("RelWith", format!("Muzak Releaser v{VERSION}"));

    let rows: Vec<TrackRow> = sc
        .tracks
        .iter()
        .enumerate()
        .map(|(i, tr)| {
            let s = tr.secs.round() as u64;
            let mut times = HashMap::new();
            times.insert("Ptit", text::fmt_mmss(s, lz));
            times.insert("hhhPtit", text::fmt_hhmmss(s));
            times.insert("hhLPtit", text::fmt_hhmmss(s));
            TrackRow { cd: tr.cd, number: format!("{:02}", tr.number), name: a(&nfo_track_name(r, i, cfg)), times }
        })
        .collect();
    let cd_times: Vec<String> = cd_secs.iter().map(|s| text::fmt_mmss(*s, lz)).collect();
    let out = skl::render(skl_text, &v, &rows, &cd_times, cfg.wrap_tags);
    NfoText { text: out.text, unknown_tags: out.unknown_tags }
}

// ---------------------------------------------------------------- sfv / m3u

pub fn crc32_file(p: &Path) -> std::io::Result<u32> {
    use std::io::Read;
    let mut f = std::fs::File::open(p)?;
    let mut h = crc32fast::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize())
}

/// `files`: (name as listed, path on disk).
pub fn make_sfv(files: &[(String, PathBuf)], cfg: &Config) -> std::io::Result<String> {
    let mut s = String::new();
    let now = Local::now();
    if cfg.sfv_comments {
        s.push_str(&format!(
            "; Generated by Muzak Releaser v{VERSION} on {} at {}\r\n;\r\n",
            now.format("%Y-%m-%d"),
            now.format("%H:%M:%S")
        ));
        for (name, p) in files {
            let md = std::fs::metadata(p)?;
            let mt: chrono::DateTime<Local> = md.modified().map(Into::into).unwrap_or(now);
            s.push_str(&format!("; {:>12}  {} {}\r\n", md.len(), mt.format("%H:%M.%S %Y-%m-%d"), name));
        }
    }
    for (name, p) in files {
        s.push_str(&format!("{} {:08X}\r\n", name, crc32_file(p)?));
    }
    Ok(s)
}

pub fn make_m3u(names: &[String]) -> String {
    names.iter().map(|n| format!("{n}\r\n")).collect()
}

/// Verify an existing .sfv; returns (name, ok/missing/bad) lines.
pub fn verify_sfv(sfv: &Path) -> anyhow::Result<Vec<(String, &'static str)>> {
    let dir = sfv.parent().unwrap_or(Path::new("."));
    let text = text::cp437_decode(&std::fs::read(sfv)?);
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') {
            continue;
        }
        let Some((name, crc)) = line.rsplit_once(' ') else { continue };
        let Ok(want) = u32::from_str_radix(crc.trim(), 16) else { continue };
        let p = dir.join(name.trim());
        let status = match crc32_file(&p) {
            Ok(got) if got == want => "OK",
            Ok(_) => "BAD",
            Err(_) => "MISSING",
        };
        out.push((name.trim().to_string(), status));
    }
    Ok(out)
}

// ---------------------------------------------------------------- tagging

pub fn write_tags(sc: &Scan, r: &ReleaseInfo, cfg: &Config, log: &mut Vec<String>) -> anyhow::Result<()> {
    let year: Option<u16> = r.year.trim().get(..4).and_then(|y| y.parse().ok());
    let multicd = sc.multicd();
    for (i, t) in sc.tracks.iter().enumerate() {
        let e = r.tracks.get(i).cloned().unwrap_or_default();
        let artist = cfg.tag_case.apply(if e.artist.trim().is_empty() { &r.artist } else { &e.artist });
        let title = cfg.tag_case.apply(&e.title);
        let mut album = cfg.tag_case.apply(&r.album);
        if r.catno_in_album_tag && !r.catno.trim().is_empty() {
            album = format!("{album} ({})", r.catno.trim());
        }
        let on_cd = sc.tracks_on(t.cd).count() as u32;
        let (num, total) = if multicd && !cfg.multicd_tag_restart {
            let before: u32 = (1..t.cd).map(|c| sc.tracks_on(c).count() as u32).sum();
            (before + t.number, sc.tracks.len() as u32)
        } else {
            (t.number, on_cd)
        };
        let comment = if !r.comment.trim().is_empty() {
            r.comment.clone()
        } else if !cfg.comment.trim().is_empty() {
            cfg.comment.clone()
        } else if cfg.label_in_comment && !r.label.trim().is_empty() {
            r.label.clone()
        } else {
            cfg.url.clone()
        };

        let fill = |tag: &mut Tag| {
            tag.set_artist(artist.clone());
            tag.set_title(title.clone());
            tag.set_album(album.clone());
            if let Some(y) = year {
                tag.set_date(lofty::tag::items::Timestamp { year: y, ..Default::default() });
            }
            tag.set_track(num);
            if cfg.track_with_total {
                tag.set_track_total(total);
            } else {
                tag.remove_track_total();
            }
            if multicd {
                tag.set_disk(t.cd);
                tag.set_disk_total(sc.cd_count());
            }
            if !r.genre.trim().is_empty() {
                tag.set_genre(r.genre.trim().to_string());
            }
            if comment.trim().is_empty() {
                tag.remove_comment();
            } else {
                tag.set_comment(comment.clone());
            }
        };

        let path = &t.path;
        match t.format {
            Format::Mp3 => {
                let old = lofty::read_from_path(path)?;
                let _ = TagType::Ape.remove_from_path(path, WriteOptions::default());
                let mut v2 = old.tag(TagType::Id3v2).cloned().unwrap_or_else(|| Tag::new(TagType::Id3v2));
                fill(&mut v2);
                if !r.label.trim().is_empty() {
                    v2.insert_text(ItemKey::Publisher, r.label.trim().to_string());
                }
                if !r.catno.trim().is_empty() {
                    v2.insert_text(ItemKey::CatalogNumber, r.catno.trim().to_string());
                }
                if !cfg.group.trim().is_empty() {
                    v2.insert_text(ItemKey::EncodedBy, cfg.group.trim().to_string());
                }
                let opts = WriteOptions::default().use_id3v23(cfg.id3v23);
                v2.save_to_path(path, opts)?;
                if cfg.id3v1 {
                    let mut v1 = Tag::new(TagType::Id3v1);
                    fill(&mut v1);
                    v1.save_to_path(path, WriteOptions::default())?;
                } else {
                    let _ = TagType::Id3v1.remove_from_path(path, WriteOptions::default());
                }
            }
            Format::Flac | Format::Ogg => {
                let old = lofty::read_from_path(path)?;
                if t.format == Format::Flac {
                    for tt in [TagType::Id3v2, TagType::Id3v1, TagType::Ape] {
                        let _ = tt.remove_from_path(path, WriteOptions::default());
                    }
                }
                let mut vc = old.tag(TagType::VorbisComments).cloned().unwrap_or_else(|| Tag::new(TagType::VorbisComments));
                fill(&mut vc);
                if !r.label.trim().is_empty() {
                    vc.insert_text(ItemKey::Label, r.label.trim().to_string());
                }
                if !r.catno.trim().is_empty() {
                    vc.insert_text(ItemKey::CatalogNumber, r.catno.trim().to_string());
                }
                if t.format == Format::Flac && cfg.flac_remove_pictures {
                    while !vc.pictures().is_empty() {
                        vc.remove_picture(0);
                    }
                }
                vc.save_to_path(path, WriteOptions::default())?;
            }
            Format::Mpc => {
                let _ = TagType::Id3v2.remove_from_path(path, WriteOptions::default());
                let old = lofty::read_from_path(path)?;
                let mut ape = old.tag(TagType::Ape).cloned().unwrap_or_else(|| Tag::new(TagType::Ape));
                fill(&mut ape);
                ape.save_to_path(path, WriteOptions::default())?;
            }
        }
        log.push(format!("tagged {}", path.display()));
    }
    Ok(())
}

// ---------------------------------------------------------------- jpeg

/// Remove APP1 (EXIF/XMP) and APP13 (IPTC) segments from a JPEG.
pub fn strip_jpeg_meta(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut out = vec![0xFF, 0xD8];
    let mut i = 2;
    let mut changed = false;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            return None;
        }
        let marker = data[i + 1];
        if marker == 0xDA {
            out.extend_from_slice(&data[i..]);
            return changed.then_some(out);
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        if i + 2 + len > data.len() {
            return None;
        }
        if marker == 0xE1 || marker == 0xED {
            changed = true;
        } else {
            out.extend_from_slice(&data[i..i + 2 + len]);
        }
        i += 2 + len;
    }
    None
}

// ---------------------------------------------------------------- generate

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Tag, rename, nfo, sfv, m3u, folder.
    Full,
    /// Renamer mode: tag and rename only, no nfo/sfv/m3u.
    RenameOnly,
}

pub struct Outcome {
    pub release_dir: PathBuf,
    pub log: Vec<String>,
}

fn rename(from: &Path, to: &Path, log: &mut Vec<String>) -> anyhow::Result<()> {
    if from == to {
        return Ok(());
    }
    let case_only = from.parent() == to.parent()
        && from.file_name().map(|n| n.to_string_lossy().to_lowercase())
            == to.file_name().map(|n| n.to_string_lossy().to_lowercase());
    if to.exists() && !case_only {
        anyhow::bail!("{} already exists", to.display());
    }
    if case_only {
        // two-step so case-insensitive filesystems accept it
        let tmp = to.with_extension("mp3r-tmp");
        std::fs::rename(from, &tmp)?;
        std::fs::rename(&tmp, to)?;
    } else {
        std::fs::rename(from, to)?;
    }
    log.push(format!("renamed {} -> {}", from.display(), to.file_name().unwrap().to_string_lossy()));
    Ok(())
}

/// Do it: tag, rename, write nfo/sfv/m3u, rename the folder.
pub fn generate(sc: &Scan, r: &ReleaseInfo, cfg: &mut Config, mode: Mode) -> anyhow::Result<Outcome> {
    let names = compute_names(sc, r, cfg);
    let mut log = Vec::new();
    if sc.tracks.is_empty() {
        anyhow::bail!("no audio files");
    }
    if sc.tracks.iter().any(|t| t.format == Format::Flac) && r.genre.trim().is_empty() {
        anyhow::bail!("FLAC releases need a genre");
    }

    write_tags(sc, r, cfg, &mut log)?;

    // rename tracks
    let mut new_paths: Vec<PathBuf> = Vec::new();
    for (t, n) in sc.tracks.iter().zip(&names.tracks) {
        let to = t.path.with_file_name(n);
        rename(&t.path, &to, &mut log)?;
        new_paths.push(to);
    }
    // covers
    for (p, n) in sc.covers.iter().zip(&names.covers) {
        if cfg.strip_jpeg_meta
            && let Ok(data) = std::fs::read(p)
                && let Some(clean) = strip_jpeg_meta(&data) {
                    std::fs::write(p, clean)?;
                    log.push(format!("removed EXIF/IPTC from {}", p.display()));
                }
        rename(p, &p.with_file_name(n), &mut log)?;
    }

    if mode == Mode::Full {
        for p in &sc.old_meta {
            std::fs::remove_file(p)?;
            log.push(format!("removed old {}", p.display()));
        }
        cfg.release_counter += 1;
        let counter = cfg.release_counter;
        let mut sc2 = sc.clone();
        for (t, p) in sc2.tracks.iter_mut().zip(&new_paths) {
            t.size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(t.size);
            t.path = p.clone();
        }
        let base = &names.meta_base;
        let rel = |p: &Path, dir: &Path| -> String {
            p.strip_prefix(dir).unwrap_or(p).to_string_lossy().replace('\\', "/")
        };
        if sc.cd_dirs.is_empty() {
            let files: Vec<(String, PathBuf)> =
                new_paths.iter().map(|p| (rel(p, &sc.root), p.clone())).collect();
            std::fs::write(sc.root.join(format!("{base}.sfv")), make_sfv(&files, cfg)?)?;
            let m3u: Vec<String> = files.iter().map(|f| f.0.clone()).collect();
            std::fs::write(sc.root.join(format!("{base}.m3u")), make_m3u(&m3u))?;
            log.push(format!("wrote {base}.sfv, {base}.m3u"));
        } else {
            let mut all = Vec::new();
            for (cd, dir) in &sc.cd_dirs {
                let files: Vec<(String, PathBuf)> = sc2
                    .tracks
                    .iter()
                    .filter(|t| t.path.parent() == Some(dir.as_path()))
                    .map(|t| (rel(&t.path, dir), t.path.clone()))
                    .collect();
                if files.is_empty() {
                    continue;
                }
                let cd_base = insert_cd(base, *cd, cfg, r);
                std::fs::write(dir.join(format!("{cd_base}.sfv")), make_sfv(&files, cfg)?)?;
                std::fs::write(
                    dir.join(format!("{cd_base}.m3u")),
                    make_m3u(&files.iter().map(|f| f.0.clone()).collect::<Vec<_>>()),
                )?;
                log.push(format!("wrote {cd_base}.sfv/.m3u in {}", dir.display()));
                all.extend(sc2.tracks.iter().filter(|t| t.path.parent() == Some(dir.as_path())).map(|t| rel(&t.path, &sc.root)));
            }
            if cfg.super_m3u {
                std::fs::write(sc.root.join(format!("{base}.m3u")), make_m3u(&all))?;
                log.push(format!("wrote super {base}.m3u"));
            }
        }
        let nfo = render_nfo(&sc2, r, &names, cfg, counter, &load_skl(cfg));
        for u in &nfo.unknown_tags {
            log.push(format!("warning: unknown tag {u} in .skl"));
        }
        std::fs::write(sc.root.join(format!("{base}.nfo")), text::cp437_encode(&nfo.text))?;
        log.push(format!("wrote {base}.nfo"));
    }

    let mut release_dir = sc.root.clone();
    if cfg.rename_dir
        && let Some(parent) = sc.root.parent() {
            let to = parent.join(&names.release);
            if to != sc.root {
                rename(&sc.root, &to, &mut log)?;
                release_dir = to;
            }
        }
    Ok(Outcome { release_dir, log })
}

/// "00-artist-album-2014-grp" -> "00-artist-album-2014-cd1-grp"
pub fn insert_cd(base: &str, cd: u32, cfg: &Config, r: &ReleaseInfo) -> String {
    let g = cfg.meta_case.apply(&group_suffix(cfg, r));
    let tag = cfg.meta_case.apply(&format!("cd{cd}"));
    if cfg.group_on_meta && !g.is_empty() && base.ends_with(&g) {
        format!("{}-{tag}{g}", &base[..base.len() - g.len()])
    } else {
        format!("{base}-{tag}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> ReleaseInfo {
        ReleaseInfo {
            artist: "Björk".into(),
            album: "Homogenic & More".into(),
            year: "1997".into(),
            source: "WEB".into(),
            ..Default::default()
        }
    }

    #[test]
    fn names() {
        let cfg = Config::default();
        assert_eq!(generated_release_name(&info(), 1, &cfg), "Bjoerk-Homogenic_and_More-WEB-1997-GRP");
        let mut r = info();
        r.catno = "TPLP 71".into();
        r.catno_in_name = true;
        r.language = "de".into();
        r.special = "Deluxe Edition".into();
        r.flags = vec!["PROPER".into()];
        assert_eq!(
            generated_release_name(&r, 2, &cfg),
            "Bjoerk-Homogenic_and_More_(Deluxe_Edition)-(TPLP_71)-2CD-DE-WEB-PROPER-1997-GRP"
        );
        let mut r = info();
        r.special = "OST".into();
        r.artist = "".into();
        r.album = "Flick".into();
        r.source = "CD".into();
        r.year = "2012".into();
        assert_eq!(generated_release_name(&r, 1, &cfg), "OST-Flick-2012-GRP");
    }

    #[test]
    fn live_date_replaces_year() {
        let cfg = Config::default();
        let mut r = info();
        r.source = "SAT".into();
        r.live_date = "2014-12-14".into();
        assert_eq!(generated_release_name(&r, 1, &cfg), "Bjoerk-Homogenic_and_More-SAT-12-14-2014-GRP");
    }

    #[test]
    fn jpeg_strip() {
        let jpg = [0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x04, 1, 2, 0xFF, 0xDB, 0x00, 0x03, 9, 0xFF, 0xDA, 0, 2, 0xFF, 0xD9];
        let s = strip_jpeg_meta(&jpg).unwrap();
        assert_eq!(s, vec![0xFF, 0xD8, 0xFF, 0xDB, 0x00, 0x03, 9, 0xFF, 0xDA, 0, 2, 0xFF, 0xD9]);
    }
}
