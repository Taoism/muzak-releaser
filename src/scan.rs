//! Reading a release folder: audio files, tags, technical info, CDs, covers.

use crate::mpeg;
use lofty::prelude::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum Format {
    Mp3,
    Flac,
    Ogg,
    Mpc,
}

impl Format {
    pub fn from_path(p: &Path) -> Option<Format> {
        match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "mp3" => Some(Format::Mp3),
            "flac" => Some(Format::Flac),
            "ogg" => Some(Format::Ogg),
            "mpc" => Some(Format::Mpc),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Format::Mp3 => "MP3",
            Format::Flac => "FLAC",
            Format::Ogg => "OGG",
            Format::Mpc => "MPC",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Format::Mp3 => "mp3",
            Format::Flac => "flac",
            Format::Ogg => "ogg",
            Format::Mpc => "mpc",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Track {
    pub path: PathBuf,
    pub format: Format,
    /// 1-based CD number.
    pub cd: u32,
    /// Track number within its CD.
    pub number: u32,
    pub artist: String,
    pub title: String,
    pub secs: f64,
    pub size: u64,
    pub kbps: u32,
    pub sample_rate: u32,
    pub bit_depth: Option<u8>,
    pub channels: u8,
    pub mode: String,
    pub vbr: bool,
    pub encoder: Option<String>,
    pub junk_before_audio: u64,
}

/// Values found in the existing tags, used as defaults for the release form.
#[derive(Debug, Clone, Default)]
pub struct TagGuess {
    pub artist: String,
    pub album: String,
    pub year: String,
    pub genre: String,
    pub label: String,
    pub catno: String,
    pub various: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Scan {
    pub root: PathBuf,
    pub tracks: Vec<Track>,
    /// CD subfolders (CD1, CD2 ...), keyed by CD number. Empty = flat layout.
    pub cd_dirs: BTreeMap<u32, PathBuf>,
    pub covers: Vec<PathBuf>,
    pub cues: Vec<PathBuf>,
    /// Old .nfo/.sfv/.m3u that a generated release replaces.
    pub old_meta: Vec<PathBuf>,
    /// Other files carried along (pdf, log ...).
    pub extras: Vec<PathBuf>,
    pub guess: TagGuess,
    pub warnings: Vec<String>,
}

impl Scan {
    pub fn cd_count(&self) -> u32 {
        self.tracks.iter().map(|t| t.cd).max().unwrap_or(1)
    }
    pub fn multicd(&self) -> bool {
        self.cd_count() > 1
    }
    pub fn tracks_on(&self, cd: u32) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(move |t| t.cd == cd)
    }
}

/// "CD1", "cd_02", "Disc 3", "DISK-4" -> number
pub fn cd_number_of_dir(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();
    let rest = ["cd", "disc", "disk"].iter().find_map(|p| lower.strip_prefix(p))?;
    let rest = rest.trim_start_matches([' ', '_', '-', '.']);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() != rest.len() {
        return None;
    }
    digits.parse().ok().filter(|&n: &u32| (1..=99).contains(&n))
}

fn leading_number(name: &str) -> Option<(u32, usize)> {
    let digits: String = name.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 4 {
        return None;
    }
    Some((digits.parse().ok()?, digits.len()))
}

/// Split "01 - Artist - Title" / "01-artist-title" into (number, artist, title).
pub fn parse_filename(stem: &str, sep: &str) -> (Option<u32>, String, String) {
    let mut s = stem.trim().to_string();
    let mut num = None;
    if let Some((n, len)) = leading_number(&s) {
        num = Some(n);
        s = s[len..].trim_start_matches([' ', '-', '_', '.']).to_string();
    }
    let sep = sep.trim();
    let parts: Vec<String> = if s.contains(&format!(" {sep} ")) {
        s.split(&format!(" {sep} ")).map(|p| p.trim().to_string()).collect()
    } else if s.contains(' ') {
        vec![s.clone()]
    } else {
        // scene style: dashes separate fields, underscores are spaces
        s.split('-').map(|p| p.replace('_', " ").trim().to_string()).collect()
    };
    match parts.len() {
        0 => (num, String::new(), String::new()),
        1 => (num, String::new(), parts[0].clone()),
        _ => (num, parts[0].clone(), parts[1..].join(" - ")),
    }
}

fn read_track(path: &Path, cd: u32, sep: &str, warnings: &mut Vec<String>) -> Option<(Track, Option<lofty::tag::Tag>)> {
    let format = Format::from_path(path)?;
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let tagged = match lofty::read_from_path(path) {
        Ok(t) => t,
        Err(e) => {
            warnings.push(format!("{}: cannot read ({e})", path.display()));
            return None;
        }
    };
    let props = tagged.properties();
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag()).cloned();
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let (fnum, fartist, ftitle) = parse_filename(stem, sep);
    let tag_s = |f: fn(&lofty::tag::Tag) -> Option<std::borrow::Cow<'_, str>>| {
        tag.as_ref().and_then(|t| f(t).map(|c| c.trim().to_string())).filter(|s| !s.is_empty())
    };
    let artist = tag_s(|t| t.artist()).unwrap_or(fartist);
    let title = tag_s(|t| t.title()).unwrap_or(ftitle);
    let number = tag.as_ref().and_then(|t| t.track()).or(fnum).unwrap_or(0);

    let mut track = Track {
        path: path.to_path_buf(),
        format,
        cd,
        number,
        artist,
        title,
        secs: props.duration().as_secs_f64(),
        size,
        kbps: props.audio_bitrate().unwrap_or(0),
        sample_rate: props.sample_rate().unwrap_or(0),
        bit_depth: props.bit_depth(),
        channels: props.channels().unwrap_or(2),
        mode: match props.channels() {
            Some(1) => "Mono".into(),
            _ => "Stereo".into(),
        },
        vbr: format != Format::Mp3,
        encoder: None,
        junk_before_audio: 0,
    };
    if format == Format::Mp3
        && let Ok(info) = mpeg::read_info(path) {
            track.vbr = info.vbr;
            track.encoder = info.encoder.map(|e| mpeg::pretty_encoder(&e));
            track.junk_before_audio = info.junk_before_audio;
            if !info.mode.is_empty() {
                track.mode = info.mode;
            }
            if info.junk_before_audio > 0 {
                warnings.push(format!(
                    "{}: {} bytes of non-audio data before the first frame",
                    path.display(),
                    info.junk_before_audio
                ));
            }
        }
    if track.encoder.is_none() {
        track.encoder = tag.as_ref().and_then(|t| {
            t.get_string(lofty::tag::ItemKey::EncoderSoftware).map(str::to_string)
        });
    }
    Some((track, tag))
}

fn is_cover(p: &Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(), Some("jpg" | "jpeg"))
}

fn ext_is(p: &Path, exts: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    v
}

fn most_common(values: impl Iterator<Item = String>) -> (String, usize) {
    let mut counts: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for v in values.filter(|v| !v.trim().is_empty()) {
        let e = counts.entry(v.trim().to_lowercase()).or_insert((0, v.trim().to_string()));
        e.0 += 1;
    }
    let distinct = counts.len();
    let best = counts.into_values().max_by_key(|(n, _)| *n).map(|(_, s)| s).unwrap_or_default();
    (best, distinct)
}

/// Read a release folder. `sep` is the artist/title separator used to parse
/// untagged file names.
pub fn scan(root: &Path, sep: &str) -> anyhow::Result<Scan> {
    let mut sc = Scan { root: root.to_path_buf(), ..Default::default() };
    let mut tags: Vec<lofty::tag::Tag> = Vec::new();
    let add_dir = |dir: &Path, cd: u32, sc: &mut Scan, tags: &mut Vec<lofty::tag::Tag>| {
        for p in sorted_entries(dir) {
            if p.is_dir() {
                continue;
            }
            if Format::from_path(&p).is_some() {
                if let Some((t, tag)) = read_track(&p, cd, sep, &mut sc.warnings) {
                    sc.tracks.push(t);
                    tags.extend(tag);
                }
            } else if is_cover(&p) {
                sc.covers.push(p);
            } else if ext_is(&p, &["cue"]) {
                sc.cues.push(p);
            } else if ext_is(&p, &["nfo", "sfv", "m3u"]) {
                sc.old_meta.push(p);
            } else {
                sc.extras.push(p);
            }
        }
    };

    for p in sorted_entries(root) {
        if p.is_dir()
            && let Some(n) = p.file_name().and_then(|n| n.to_str()).and_then(cd_number_of_dir) {
                sc.cd_dirs.insert(n, p);
            }
    }
    add_dir(root, 1, &mut sc, &mut tags);
    let root_tracks = sc.tracks.len();
    let cd_dirs = sc.cd_dirs.clone();
    for (n, dir) in &cd_dirs {
        add_dir(dir, *n, &mut sc, &mut tags);
    }
    if !cd_dirs.is_empty() && root_tracks > 0 {
        sc.warnings.push("audio files both in the root and in CD folders; root files are counted as CD1".into());
    }

    // flat multi-CD: disc number tags, "1-01"/"101" style file names
    if cd_dirs.is_empty() && sc.tracks.len() > 1 {
        let discs: Vec<Option<u32>> = tags.iter().map(|t| t.disk()).collect();
        let tagged_discs = discs.len() == sc.tracks.len() && discs.iter().all(Option::is_some);
        if tagged_discs && discs.iter().flatten().any(|&d| d > 1) {
            for (t, d) in sc.tracks.iter_mut().zip(discs) {
                t.cd = d.unwrap_or(1).max(1);
            }
        } else {
            let names: Vec<String> = sc
                .tracks
                .iter()
                .map(|t| t.path.file_name().unwrap().to_string_lossy().to_string())
                .collect();
            // "1-01 ..." / "2-03 ..."
            let dash: Vec<Option<(u32, u32)>> = names
                .iter()
                .map(|n| {
                    let (cd, l) = leading_number(n)?;
                    let rest = n[l..].strip_prefix('-')?;
                    let (tr, _) = leading_number(rest)?;
                    (l <= 2).then_some((cd, tr))
                })
                .collect();
            if dash.iter().all(Option::is_some) && dash.iter().flatten().any(|(cd, _)| *cd > 1) {
                for (t, d) in sc.tracks.iter_mut().zip(dash.into_iter().flatten()) {
                    t.cd = d.0.max(1);
                    t.number = d.1;
                }
            } else {
                // "101-...", "201-..." (3 digits) across all files
                let three: Vec<Option<u32>> = names
                    .iter()
                    .map(|n| leading_number(n).filter(|(_, l)| *l == 3).map(|(v, _)| v))
                    .collect();
                if three.iter().all(Option::is_some) && three.iter().flatten().any(|v| v / 100 > 1) {
                    for (t, v) in sc.tracks.iter_mut().zip(three.into_iter().flatten()) {
                        t.cd = (v / 100).max(1);
                        t.number = v % 100;
                    }
                }
            }
        }
    }

    // renumber gaps / missing numbers per CD
    sc.tracks.sort_by(|a, b| {
        (a.cd, a.number == 0, a.number, a.path.file_name()).cmp(&(b.cd, b.number == 0, b.number, b.path.file_name()))
    });
    let cds: Vec<u32> = {
        let mut v: Vec<u32> = sc.tracks.iter().map(|t| t.cd).collect();
        v.dedup();
        v
    };
    // compact CD numbers to 1..n
    for (i, cd) in cds.iter().enumerate() {
        let new = i as u32 + 1;
        let mut n = 0;
        for t in sc.tracks.iter_mut().filter(|t| t.cd == *cd) {
            n += 1;
            if t.number == 0 {
                t.number = n;
            }
            t.cd = new;
        }
    }
    for cd in 1..=sc.cd_count() {
        let mut seen = std::collections::HashSet::new();
        if sc.tracks_on(cd).any(|t| !seen.insert(t.number)) {
            sc.warnings.push(format!("CD{cd}: duplicate track numbers, renumbered by order"));
            for (i, t) in sc.tracks.iter_mut().filter(|t| t.cd == cd).enumerate() {
                t.number = i as u32 + 1;
            }
        }
    }

    // guesses for the release form
    let (artist, distinct_artists) = most_common(sc.tracks.iter().map(|t| t.artist.clone()));
    let album_artist = most_common(tags.iter().filter_map(|t| {
        t.get_string(lofty::tag::ItemKey::AlbumArtist).map(str::to_string)
    }))
    .0;
    let various = distinct_artists > 1 && album_artist.is_empty()
        || ["va", "various", "various artists"].contains(&album_artist.to_lowercase().as_str());
    sc.guess = TagGuess {
        artist: if various { "VA".into() } else if !album_artist.is_empty() { album_artist } else { artist },
        album: most_common(tags.iter().filter_map(|t| t.album().map(|a| a.to_string()))).0,
        year: most_common(tags.iter().filter_map(|t| t.date().map(|d| d.year.to_string()))).0,
        genre: most_common(tags.iter().filter_map(|t| t.genre().map(|a| a.to_string()))).0,
        label: most_common(tags.iter().filter_map(|t| {
            t.get_string(lofty::tag::ItemKey::Label)
                .or_else(|| t.get_string(lofty::tag::ItemKey::Publisher))
                .map(str::to_string)
        }))
        .0,
        catno: most_common(
            tags.iter().filter_map(|t| t.get_string(lofty::tag::ItemKey::CatalogNumber).map(str::to_string)),
        )
        .0,
        various,
    };
    if sc.guess.album.is_empty() || sc.guess.artist.is_empty() {
        // fall back on the folder name: "Artist - Album" or scene "Artist-Album-2014-GRP"
        let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let (_, a, b) = parse_filename(&name, sep);
        if sc.guess.artist.is_empty() {
            sc.guess.artist = a;
        }
        if sc.guess.album.is_empty() {
            sc.guess.album = b.split(" - ").next().unwrap_or_default().to_string();
        }
    }
    let formats: std::collections::BTreeSet<Format> = sc.tracks.iter().map(|t| t.format).collect();
    if formats.len() > 1 {
        sc.warnings.push("mixed audio formats in one release".into());
    }
    if sc.tracks.is_empty() {
        sc.warnings.push("no audio files found".into());
    }
    Ok(sc)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filenames() {
        assert_eq!(parse_filename("01 - Artist - Title", "-"), (Some(1), "Artist".into(), "Title".into()));
        assert_eq!(parse_filename("03-some_artist-a_title", "-"), (Some(3), "some artist".into(), "a title".into()));
        assert_eq!(parse_filename("Title Only", "-"), (None, String::new(), "Title Only".into()));
    }
    #[test]
    fn cd_dirs() {
        assert_eq!(cd_number_of_dir("CD1"), Some(1));
        assert_eq!(cd_number_of_dir("Disc 02"), Some(2));
        assert_eq!(cd_number_of_dir("cd_3"), Some(3));
        assert_eq!(cd_number_of_dir("Covers"), None);
    }
}
