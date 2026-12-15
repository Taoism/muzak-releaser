//! Group settings (the original's grpdata/own.ini), stored as TOML.

use crate::text::{Case, DEFAULT_REPLACEMENTS};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Group tag, e.g. "GRP".
    pub group: String,
    /// Group URL, used for #Url / #CntUrl.
    pub url: String,
    pub ripper: String,
    pub supplier: String,
    pub grabber: String,
    /// Encoder fallback when no LAME/vendor tag is found.
    pub encoder: String,
    /// Group news, used for #Gnews.
    pub group_news: String,
    /// Path to the .skl template; empty = built-in generic.skl.
    pub skl: String,

    /// Add "-grp" to track filenames.
    pub group_on_files: bool,
    /// Add "-grp" to .nfo/.sfv/.m3u/.jpg names.
    pub group_on_meta: bool,
    /// Include the artist in track filenames ("01-artist-title" vs "01-title").
    pub artist_in_filenames: bool,
    /// Rename the release folder to the release name.
    pub rename_dir: bool,

    pub dir_case: Case,
    pub file_case: Case,
    pub meta_case: Case,
    pub tag_case: Case,

    /// Write ID3v1.1 next to ID3v2 on MP3s.
    pub id3v1: bool,
    /// Write ID3v2.3 (true) or ID3v2.4 (false).
    pub id3v23: bool,
    /// Track tag as "n/total".
    pub track_with_total: bool,
    /// In multi-CD releases, restart the track tag at 1 on every CD.
    pub multicd_tag_restart: bool,
    /// Remove embedded pictures from FLAC files (FLAC rules 2.0, optional).
    pub flac_remove_pictures: bool,
    /// Put the label into the comment tag.
    pub label_in_comment: bool,
    /// Comment tag text; empty = group URL.
    pub comment: String,

    /// Write the size/date comment block into the .sfv.
    pub sfv_comments: bool,
    /// Create a root "super" .m3u for multi-CD releases.
    pub super_m3u: bool,
    /// Strip EXIF/IPTC from covers.
    pub strip_jpeg_meta: bool,

    /// Prefix used for VBR bitrates in #Br, default "avg.".
    pub vbr_string: String,
    /// "320 kbps" instead of "320kbps".
    pub space_before_kbps: bool,
    /// Decimal separator for #Hz/#Size.
    pub decimal_separator: String,
    /// Delphi-style date format for #Rdate/#Sdate.
    pub date_format: String,
    /// Date format for a liveset date in the release name.
    pub live_date_format: String,
    /// Leading zero in nnn:ss times.
    pub time_leading_zero: bool,
    /// Wrap long tag values onto extra lines in the .nfo.
    pub wrap_tags: bool,
    /// Separator between artist and title in the tracklist for VA releases.
    pub track_separator: String,

    /// Warn when a file name is longer than this (0 = off).
    pub filename_limit: usize,
    /// Warn when the .nfo/.sfv/.m3u names exceed this (old 64-char rule; 0 = off).
    pub meta_name_limit: usize,

    /// Character replacements (from, to) applied to names and the .nfo.
    pub replacements: Vec<(String, String)>,

    /// Personal release counter (#Rc), incremented on every generated release.
    pub release_counter: u64,

    /// GUI theme: follow the OS, or fixed light/dark.
    pub theme: Theme,
    /// Last folder opened in the GUI.
    pub last_dir: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            group: "GRP".into(),
            url: String::new(),
            ripper: String::new(),
            supplier: String::new(),
            grabber: String::new(),
            encoder: "LAME 3.100".into(),
            group_news: String::new(),
            skl: String::new(),
            group_on_files: false,
            group_on_meta: true,
            artist_in_filenames: true,
            rename_dir: true,
            dir_case: Case::AsTyped,
            file_case: Case::Lower,
            meta_case: Case::Lower,
            tag_case: Case::AsTyped,
            id3v1: true,
            id3v23: true,
            track_with_total: true,
            multicd_tag_restart: false,
            flac_remove_pictures: false,
            label_in_comment: false,
            comment: String::new(),
            sfv_comments: true,
            super_m3u: true,
            strip_jpeg_meta: true,
            vbr_string: "avg.".into(),
            space_before_kbps: true,
            decimal_separator: ".".into(),
            date_format: "yyyy-mm-dd".into(),
            live_date_format: "mm-dd-yyyy".into(),
            time_leading_zero: true,
            wrap_tags: true,
            track_separator: " - ".into(),
            filename_limit: 128,
            meta_name_limit: 0,
            replacements: DEFAULT_REPLACEMENTS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            release_counter: 0,
            theme: Theme::System,
            last_dir: String::new(),
        }
    }
}

impl Config {
    /// `MUZAK_RELEASER_CONFIG`, else the per-user config folder.
    pub fn default_path() -> PathBuf {
        if let Some(p) = std::env::var_os("MUZAK_RELEASER_CONFIG") {
            return PathBuf::from(p);
        }
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("muzak-releaser")
            .join("config.toml")
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path)?;
        Ok(toml::from_str(&text)?)
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}
