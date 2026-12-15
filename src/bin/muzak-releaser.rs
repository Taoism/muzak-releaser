//! Command-line front end.

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use muzak_releaser::config::Config;
use muzak_releaser::release::{self, Mode, ReleaseInfo};
use muzak_releaser::scan;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "muzak-releaser", version, about = "Scene-style MP3/FLAC/OGG/MPC release creator (Muzak Releaser, a rebuild of MorGoTH's MP3Releaser)")]
struct Cli {
    /// Config file (default: per-user config.toml)
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show what is in a folder and the names a release would get
    Scan {
        dir: PathBuf,
        #[command(flatten)]
        form: Form,
    },
    /// Print the .nfo that would be written
    Nfo {
        dir: PathBuf,
        #[command(flatten)]
        form: Form,
    },
    /// Tag, rename and write .nfo/.sfv/.m3u (use --dry-run first)
    Release {
        dir: PathBuf,
        #[command(flatten)]
        form: Form,
        /// Only print the plan
        #[arg(long)]
        dry_run: bool,
        /// Renamer mode: tag and rename only, no .nfo/.sfv/.m3u
        #[arg(long)]
        rename_only: bool,
    },
    /// Check files against an .sfv
    Verify { sfv: PathBuf },
    /// Print the config path, or write the default config there
    Config {
        #[arg(long)]
        init: bool,
    },
}

#[derive(Args, Default)]
struct Form {
    /// Release form as TOML (fields of ReleaseInfo); flags below override it
    #[arg(long)]
    form: Option<PathBuf>,
    #[arg(long)]
    artist: Option<String>,
    #[arg(long)]
    album: Option<String>,
    #[arg(long)]
    year: Option<String>,
    #[arg(long)]
    genre: Option<String>,
    #[arg(long)]
    style: Option<String>,
    #[arg(long)]
    label: Option<String>,
    #[arg(long)]
    catno: Option<String>,
    /// Put the catalog number into the release name
    #[arg(long)]
    catno_in_name: bool,
    /// CD, WEB, VINYL, SAT, FM, ...
    #[arg(long)]
    source: Option<String>,
    /// Two-letter language code (EN is not added to the name)
    #[arg(long)]
    language: Option<String>,
    #[arg(long)]
    country: Option<String>,
    /// Addition like EP, CDS, VLS, Bootleg (repeatable)
    #[arg(long = "add")]
    additions: Vec<String>,
    /// Special: "Deluxe Edition", OST, MAG, ...
    #[arg(long)]
    special: Option<String>,
    /// PROPER, REPACK, TRACKFIX, READNFO, DIRFIX ... (repeatable)
    #[arg(long = "flag")]
    flags: Vec<String>,
    /// Internal release (GRP_INT)
    #[arg(long)]
    internal: bool,
    /// Album, Single, EP, Compilation ...
    #[arg(long = "type")]
    release_type: Option<String>,
    /// Liveset date (yyyy-mm-dd), replaces the year in the name
    #[arg(long)]
    live_date: Option<String>,
    #[arg(long)]
    street_date: Option<String>,
    /// Release notes for #Rnotes (text, or @file)
    #[arg(long)]
    notes: Option<String>,
    #[arg(long)]
    comment: Option<String>,
    /// Buy URL (#2ndUrl)
    #[arg(long)]
    url2: Option<String>,
    /// Use this release name instead of the generated one
    #[arg(long)]
    name: Option<String>,
    /// Group tag, overrides the config
    #[arg(long)]
    group: Option<String>,
    /// .skl template, overrides the config
    #[arg(long)]
    skl: Option<PathBuf>,
}

fn build(dir: &std::path::Path, f: &Form, cfg: &mut Config) -> Result<(scan::Scan, ReleaseInfo)> {
    if let Some(g) = &f.group {
        cfg.group = g.clone();
    }
    if let Some(s) = &f.skl {
        cfg.skl = s.to_string_lossy().into();
    }
    let sc = scan::scan(dir, &cfg.track_separator).with_context(|| format!("scanning {}", dir.display()))?;
    let mut r = ReleaseInfo::from_scan(&sc, cfg);
    if let Some(p) = &f.form {
        let text = std::fs::read_to_string(p)?;
        let mut loaded: ReleaseInfo = toml::from_str(&text)?;
        if loaded.tracks.is_empty() {
            loaded.tracks = r.tracks.clone();
        }
        r = loaded;
    }
    macro_rules! set {
        ($($f:ident),*) => { $( if let Some(v) = &f.$f { r.$f = v.clone(); } )* };
    }
    set!(artist, album, year, genre, style, label, catno, source, language, country, special, live_date, street_date, comment, url2);
    if let Some(t) = &f.release_type {
        r.release_type = t.clone();
    }
    if let Some(n) = &f.name {
        r.name_override = n.clone();
    }
    if let Some(n) = &f.notes {
        r.notes = match n.strip_prefix('@') {
            Some(path) => std::fs::read_to_string(path)?,
            None => n.replace("\\n", "\n"),
        };
    }
    if f.catno_in_name {
        r.catno_in_name = true;
    }
    if f.internal {
        r.internal = true;
    }
    if !f.additions.is_empty() {
        r.additions = f.additions.clone();
    }
    if !f.flags.is_empty() {
        r.flags = f.flags.clone();
    }
    if r.artist.trim().eq_ignore_ascii_case("va") {
        // keep per-track artists, that is what VA means
    } else if f.artist.is_some() {
        // a new release artist replaces track artists that matched the old one
        let old = sc.guess.artist.to_lowercase();
        for t in &mut r.tracks {
            if t.artist.to_lowercase() == old || t.artist.is_empty() {
                t.artist = r.artist.clone();
            }
        }
    }
    Ok((sc, r))
}

fn print_plan(sc: &scan::Scan, r: &ReleaseInfo, cfg: &Config) -> release::Names {
    let names = release::compute_names(sc, r, cfg);
    println!("folder : {}", sc.root.display());
    println!("release: {}", names.release);
    println!("meta   : {}.nfo / .sfv / .m3u", names.meta_base);
    println!("tracks : {} on {} CD(s)", sc.tracks.len(), sc.cd_count());
    for (t, n) in sc.tracks.iter().zip(&names.tracks) {
        let old = t.path.strip_prefix(&sc.root).unwrap_or(&t.path).display().to_string();
        let new = t.path.parent().unwrap().join(n);
        let new = new.strip_prefix(&sc.root).unwrap_or(&new).display().to_string();
        let mark = if old == new { "=" } else { ">" };
        println!("  {old}\n    {mark} {new}  [{} kbps{} {:.0}s]", t.kbps, if t.vbr { " VBR" } else { "" }, t.secs);
    }
    for (p, n) in sc.covers.iter().zip(&names.covers) {
        println!("  cover {} > {n}", p.file_name().unwrap().to_string_lossy());
    }
    for p in &sc.old_meta {
        println!("  remove {}", p.file_name().unwrap().to_string_lossy());
    }
    for w in sc.warnings.iter().chain(&names.warnings) {
        println!("warning: {w}");
    }
    names
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let cfg_path = cli.config.clone().unwrap_or_else(Config::default_path);
    let mut cfg = Config::load(&cfg_path).with_context(|| format!("reading {}", cfg_path.display()))?;
    match cli.cmd {
        Cmd::Config { init } => {
            if init {
                if cfg_path.exists() {
                    println!("{} exists, left alone", cfg_path.display());
                } else {
                    Config::default().save(&cfg_path)?;
                    println!("wrote {}", cfg_path.display());
                }
            } else {
                println!("{}", cfg_path.display());
            }
        }
        Cmd::Scan { dir, form } => {
            let (sc, r) = build(&dir, &form, &mut cfg)?;
            print_plan(&sc, &r, &cfg);
        }
        Cmd::Nfo { dir, form } => {
            let (sc, r) = build(&dir, &form, &mut cfg)?;
            let names = release::compute_names(&sc, &r, &cfg);
            let nfo = release::render_nfo(&sc, &r, &names, &cfg, cfg.release_counter + 1, &release::load_skl(&cfg));
            print!("{}", nfo.text.replace("\r\n", "\n"));
            for u in nfo.unknown_tags {
                eprintln!("warning: unknown tag {u}");
            }
        }
        Cmd::Release { dir, form, dry_run, rename_only } => {
            let (sc, r) = build(&dir, &form, &mut cfg)?;
            print_plan(&sc, &r, &cfg);
            if dry_run {
                println!("dry run: nothing changed");
                return Ok(());
            }
            let mode = if rename_only { Mode::RenameOnly } else { Mode::Full };
            let out = release::generate(&sc, &r, &mut cfg, mode)?;
            for l in &out.log {
                println!("{l}");
            }
            if mode == Mode::Full && cfg_path.exists() {
                cfg.save(&cfg_path)?; // release counter
            }
            println!("done: {}", out.release_dir.display());
        }
        Cmd::Verify { sfv } => {
            let mut bad = 0;
            for (n, s) in release::verify_sfv(&sfv)? {
                if s != "OK" {
                    bad += 1;
                }
                println!("{s:8} {n}");
            }
            if bad > 0 {
                anyhow::bail!("{bad} file(s) failed");
            }
        }
    }
    Ok(())
}
