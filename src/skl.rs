//! .skl template engine (the .nfo skeleton format of the original tool).
//!
//! Rules, reconstructed from generic.skl and the changelogs:
//! * `#Tag` is replaced by its value. Runs of 2+ spaces are elastic, so the
//!   text after a value (box borders, `[#Ptit]`, `kHz`) stays in its column
//!   whenever the value fits.
//! * `Size#` and `Tpti#` are right aligned: the value ends where the `#` is.
//! * `#Release` and `#CntUrl` are centered between the line's borders.
//! * Values that do not fit wrap onto extra lines that copy the borders
//!   (option `wrap`); multi-line values (#Rnotes, #Gnews) always do.
//! * The line holding `#Trk` repeats once per track; a following line that
//!   holds only `#Trk` is the layout for wrapped track names.
//! * `#TptCTT#` is the playtime of one CD; in multi-CD releases its line is
//!   printed after every CD's tracks.
//! * A line whose `#Ldate` is empty is removed.

use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tag {
    Prefix(&'static str),
    /// Right aligned, written as `Name#`.
    Suffix(&'static str),
}

impl Tag {
    /// Width of the tag in the template, including its '#'.
    pub fn width(self) -> usize {
        match self {
            Tag::Prefix(s) | Tag::Suffix(s) => s.len() + 1,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Tag::Prefix(s) | Tag::Suffix(s) => s,
        }
    }
}

/// Every tag the engine knows (without the leading '#').
pub const PREFIX_TAGS: &[&str] = &[
    "TptCTT#", "Releasenc", "Release", "RName", "Artist", "Albwthadd", "Album", "CntUrl", "2ndUrl", "Url", "Rip",
    "Sup", "Genre", "Style", "Subgenre", "Rdate", "Sdate", "Ldate", "Year", "Y", "Grab", "Enc", "Br", "10Hz", "Hz",
    "Mode", "Tn", "Sn", "hhhCpti", "hhLCpti", "Cpti", "hhhTpti", "hhLTpti", "Tpti", "hhhPtit", "hhLPtit", "Ptit",
    "Company", "Size", "Language", "Country", "Format", "Typ", "Type", "Source", "Catnr", "Rc", "Rnotes", "Gnews",
    "Bm", "Fullrelease", "RelWith", "Comment", "Trk", "N",
];
pub const SUFFIX_TAGS: &[&str] = &["Size", "Tpti"];

fn is_centered(t: Tag) -> bool {
    matches!(t, Tag::Prefix("Release" | "CntUrl"))
}
fn is_time(t: Tag) -> bool {
    let n = t.name();
    n.ends_with("Ptit") || n.ends_with("Tpti") || n.ends_with("Cpti") || n == "TptCTT#"
}

#[derive(Debug, Clone)]
enum Item {
    Text(String),
    Gap(usize),
    Tag(Tag),
}

#[derive(Debug, Clone)]
struct Line {
    items: Vec<(usize, Item)>, // (column, item)
    width: usize,
}

impl Line {
    fn tags(&self) -> impl Iterator<Item = Tag> + '_ {
        self.items.iter().filter_map(|(_, i)| if let Item::Tag(t) = i { Some(*t) } else { None })
    }
    fn has(&self, name: &str) -> bool {
        self.tags().any(|t| t.name() == name)
    }
}

fn match_tag(chars: &[char], i: usize) -> Option<Tag> {
    let rest: String = chars[i..].iter().take(12).collect();
    if chars[i] == '#' {
        let after = &rest[1..];
        // longest first
        let mut best: Option<&'static str> = None;
        for t in PREFIX_TAGS {
            if after.starts_with(t) && best.is_none_or(|b| b.len() < t.len()) {
                let next = after[t.len()..].chars().next();
                if t.ends_with('#') || !next.is_some_and(|c| c.is_ascii_alphanumeric()) {
                    best = Some(t);
                }
            }
        }
        return best.map(Tag::Prefix);
    }
    let prev_ok = i == 0 || !(chars[i - 1].is_ascii_alphanumeric() || chars[i - 1] == '#');
    if prev_ok {
        for t in SUFFIX_TAGS {
            if rest.starts_with(&format!("{t}#")) {
                return Some(Tag::Suffix(t));
            }
        }
    }
    None
}

fn parse_line(s: &str, unknown: &mut Vec<String>) -> Line {
    let chars: Vec<char> = s.chars().collect();
    let mut items: Vec<(usize, Item)> = Vec::new();
    let mut text = String::new();
    let mut text_col = 0;
    let mut i = 0;
    let flush_text = |text: &mut String, col: usize, items: &mut Vec<(usize, Item)>| {
        if text.is_empty() {
            return;
        }
        // split into text and elastic gaps (2+ spaces)
        let cs: Vec<char> = text.chars().collect();
        let mut j = 0;
        let mut cur = String::new();
        let mut cur_col = col;
        while j < cs.len() {
            if cs[j] == ' ' {
                let run = cs[j..].iter().take_while(|&&c| c == ' ').count();
                if run >= 2 {
                    if !cur.is_empty() {
                        items.push((cur_col, Item::Text(std::mem::take(&mut cur))));
                    }
                    items.push((col + j, Item::Gap(run)));
                    j += run;
                    cur_col = col + j;
                    continue;
                }
            }
            if cur.is_empty() {
                cur_col = col + j;
            }
            cur.push(cs[j]);
            j += 1;
        }
        if !cur.is_empty() {
            items.push((cur_col, Item::Text(cur)));
        }
        text.clear();
    };
    while i < chars.len() {
        if let Some(t) = match_tag(&chars, i) {
            flush_text(&mut text, text_col, &mut items);
            items.push((i, Item::Tag(t)));
            i += t.width();
            text_col = i;
            continue;
        }
        if chars[i] == '#' && chars.get(i + 1).is_some_and(|c| c.is_ascii_alphabetic()) {
            let word: String = chars[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '#').collect();
            unknown.push(word);
        }
        if text.is_empty() {
            text_col = i;
        }
        text.push(chars[i]);
        i += 1;
    }
    flush_text(&mut text, text_col, &mut items);
    Line { items, width: chars.len() }
}

/// A block = consecutive non-gap items.
#[derive(Debug, Clone)]
struct Block {
    col: usize,
    items: Vec<Item>,
}

impl Block {
    fn tags(&self) -> Vec<Tag> {
        self.items.iter().filter_map(|i| if let Item::Tag(t) = i { Some(*t) } else { None }).collect()
    }
    fn is_border(&self) -> bool {
        self.tags().is_empty()
            && self.items.iter().all(|i| match i {
                Item::Text(t) => t.chars().all(|c| !c.is_alphanumeric()),
                _ => true,
            })
    }
    fn orig_len(&self) -> usize {
        self.items
            .iter()
            .map(|i| match i {
                Item::Text(t) => t.chars().count(),
                Item::Tag(t) => t.width(),
                Item::Gap(n) => *n,
            })
            .sum()
    }
}

fn blocks(line: &Line) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut cur: Option<Block> = None;
    for (col, it) in &line.items {
        match it {
            Item::Gap(_) => {
                if let Some(b) = cur.take() {
                    out.push(b);
                }
            }
            _ => {
                cur.get_or_insert_with(|| Block { col: *col, items: vec![] }).items.push(it.clone());
            }
        }
    }
    if let Some(b) = cur {
        out.push(b);
    }
    out
}

pub type Values = HashMap<&'static str, String>;

pub struct Engine<'a> {
    pub values: &'a Values,
    pub wrap: bool,
}

impl Engine<'_> {
    fn value(&self, t: Tag) -> String {
        let key = match t {
            Tag::Suffix(n) => match n {
                "Size" => "Size#",
                _ => "Tpti#",
            },
            Tag::Prefix(n) => n,
        };
        self.values.get(key).cloned().unwrap_or_default()
    }

    fn render_block(&self, b: &Block, overrides: &HashMap<&str, String>) -> (String, isize) {
        // returns text and column shift (negative = starts left of template col)
        let mut s = String::new();
        let mut shift: isize = 0;
        let n = b.items.len();
        for (idx, it) in b.items.iter().enumerate() {
            match it {
                Item::Text(t) => s.push_str(t),
                Item::Gap(g) => s.push_str(&" ".repeat(*g)),
                Item::Tag(t) => {
                    let v = overrides.get(t.name()).cloned().unwrap_or_else(|| self.value(*t));
                    let v = v.lines().next().unwrap_or("").to_string();
                    let vl = v.chars().count();
                    match t {
                        Tag::Suffix(_) => {
                            if idx == 0 {
                                shift = t.width() as isize - vl as isize;
                                s.push_str(&v);
                            } else {
                                s.push_str(&format!("{:>w$}", v, w = t.width()));
                            }
                        }
                        Tag::Prefix(_) if is_time(*t) && vl < t.width() && idx + 1 < n => {
                            s.push_str(&format!("{:>w$}", v, w = t.width()));
                        }
                        _ => s.push_str(&v),
                    }
                }
            }
        }
        (s, shift)
    }

    /// Render one template line; returns 0..n output lines.
    fn render_line(&self, line: &Line, overrides: &HashMap<&str, String>, cont: Option<&Line>) -> Vec<String> {
        let bl = blocks(line);
        if bl.is_empty() {
            return vec![" ".repeat(line.width)];
        }
        let left_border = bl.first().is_some_and(|b| b.is_border() && bl.len() > 1).then_some(0);
        let right_border = (bl.len() > 1 && bl.last().unwrap().is_border()).then_some(bl.len() - 1);
        let content: Vec<usize> =
            (0..bl.len()).filter(|i| Some(*i) != left_border && Some(*i) != right_border).collect();

        // value of every tag, for wrap/multiline decisions
        let val = |t: Tag| overrides.get(t.name()).cloned().unwrap_or_else(|| self.value(t));

        // find a single wrappable tag at the end of a content block
        let mut extra: Vec<String> = Vec::new(); // continuation chunks
        let mut wrap_tag: Option<(usize, Tag)> = None;
        let mut first_chunk: Option<String> = None;
        for &ci in &content {
            let b = &bl[ci];
            if let Some(Item::Tag(t)) = b.items.last() {
                if matches!(t, Tag::Suffix(_)) || is_time(*t) {
                    continue;
                }
                let v = val(*t);
                let tag_col = b.col + b.orig_len() - t.width();
                // available width: up to the next block (keep 1 space) or the template width
                let next_col = bl.get(ci + 1).map(|n| n.col).unwrap_or(line.width.max(tag_col + t.width()));
                let avail = next_col.saturating_sub(tag_col + 1).max(t.width());
                let paras: Vec<&str> = v.split('\n').map(|p| p.trim_end_matches('\r')).collect();
                let too_long = paras.iter().any(|p| p.chars().count() > avail);
                if paras.len() > 1 || (self.wrap && too_long && (bl.get(ci + 1).is_some() || cont.is_some())) {
                    let mut chunks: Vec<String> = Vec::new();
                    for p in paras {
                        if p.trim().is_empty() {
                            chunks.push(String::new());
                        } else if self.wrap {
                            chunks.extend(crate::text::wrap(p, avail));
                        } else {
                            chunks.push(p.to_string());
                        }
                    }
                    first_chunk = Some(chunks.remove(0));
                    extra = chunks;
                    wrap_tag = Some((tag_col, *t));
                    break;
                }
            }
        }
        let mut ov = overrides.clone();
        if let (Some((_, t)), Some(c)) = (wrap_tag, &first_chunk) {
            ov.insert(t.name(), c.clone());
        }

        let mut out = String::new();
        let mut cursor = 0usize;
        let place = |out: &mut String, cursor: &mut usize, col: usize, s: &str| {
            let col = if *cursor == 0 { col } else { col.max(*cursor + 1) };
            out.push_str(&" ".repeat(col - *cursor));
            out.push_str(s);
            *cursor = col + s.chars().count();
        };
        let centered_only = content.len() == 1 && bl[content[0]].tags().iter().any(|t| is_centered(*t));
        for (bi, b) in bl.iter().enumerate() {
            let (s, shift) = self.render_block(b, &ov);
            let mut col = (b.col as isize + shift).max(0) as usize;
            if centered_only && content[0] == bi {
                let lo = left_border.map(|i| bl[i].col + bl[i].orig_len() + 1).unwrap_or(0);
                let hi = right_border.map(|i| bl[i].col.saturating_sub(1)).unwrap_or(line.width);
                let w = hi.saturating_sub(lo);
                let len = s.chars().count();
                col = if len < w { lo + (w - len) / 2 } else { lo };
            }
            place(&mut out, &mut cursor, col, &s);
        }
        let mut lines = vec![out.trim_end().to_string()];

        if let Some((tag_col, t)) = wrap_tag {
            // continuation layout: the explicit template, or this line's borders
            let (tmpl, col): (Option<&Line>, usize) = match cont {
                Some(c) => {
                    let col = c
                        .items
                        .iter()
                        .find_map(|(col, i)| matches!(i, Item::Tag(x) if x.name() == t.name()).then_some(*col))
                        .unwrap_or(tag_col);
                    (Some(c), col)
                }
                None => (None, tag_col),
            };
            let border_src = tmpl.unwrap_or(line);
            let bb = blocks(border_src);
            let lb = bb.first().filter(|b| b.is_border() && bb.len() > 1);
            let rb = bb.last().filter(|b| b.is_border() && bb.len() > 1);
            for chunk in extra {
                let mut o = String::new();
                let mut c = 0usize;
                if let Some(b) = lb {
                    let (s, _) = self.render_block(b, &HashMap::new());
                    place(&mut o, &mut c, b.col, &s);
                }
                if !chunk.is_empty() {
                    place(&mut o, &mut c, col, &chunk);
                }
                if let Some(b) = rb {
                    let (s, _) = self.render_block(b, &HashMap::new());
                    place(&mut o, &mut c, b.col, &s);
                }
                lines.push(o.trim_end().to_string());
            }
        }
        lines
    }

    /// The line's borders with `text` at column `col`.
    fn text_line(&self, line: &Line, col: usize, text: &str) -> String {
        let bl = blocks(line);
        let mut o = String::new();
        let mut c = 0usize;
        let place = |out: &mut String, cursor: &mut usize, col: usize, s: &str| {
            let col = if *cursor == 0 { col } else { col.max(*cursor + 1) };
            out.push_str(&" ".repeat(col - *cursor));
            out.push_str(s);
            *cursor = col + s.chars().count();
        };
        let lb = bl.first().filter(|b| b.is_border() && bl.len() > 1);
        let rb = bl.last().filter(|b| b.is_border() && bl.len() > 1);
        if let Some(b) = lb {
            place(&mut o, &mut c, b.col, &self.render_block(b, &HashMap::new()).0);
        }
        place(&mut o, &mut c, col, text);
        if let Some(b) = rb {
            place(&mut o, &mut c, b.col, &self.render_block(b, &HashMap::new()).0);
        }
        o.trim_end().to_string()
    }

    /// A line with only borders (used between CDs).
    fn blank_line(&self, line: &Line) -> String {
        let bl = blocks(line);
        let mut o = String::new();
        let mut c = 0usize;
        let place = |out: &mut String, cursor: &mut usize, col: usize, s: &str| {
            let col = if *cursor == 0 { col } else { col.max(*cursor + 1) };
            out.push_str(&" ".repeat(col - *cursor));
            out.push_str(s);
            *cursor = col + s.chars().count();
        };
        if bl.len() > 1 {
            for b in [bl.first().unwrap(), bl.last().unwrap()] {
                if b.is_border() {
                    let (s, _) = self.render_block(b, &HashMap::new());
                    place(&mut o, &mut c, b.col, &s);
                }
            }
        }
        o.trim_end().to_string()
    }
}

/// One tracklist entry.
#[derive(Debug, Clone)]
pub struct TrackRow {
    pub cd: u32,
    pub number: String,
    pub name: String,
    /// Track time strings by tag name: Ptit, hhhPtit, hhLPtit.
    pub times: HashMap<&'static str, String>,
}

pub struct Rendered {
    pub text: String,
    pub unknown_tags: Vec<String>,
}

/// Render a whole .skl template.
/// `cd_times` holds the #TptCTT# value per CD (index 0 = CD1).
pub fn render(skl: &str, values: &Values, tracks: &[TrackRow], cd_times: &[String], wrap: bool) -> Rendered {
    let mut unknown = Vec::new();
    let lines: Vec<Line> = skl.lines().map(|l| parse_line(l.trim_end_matches('\r'), &mut unknown)).collect();
    let eng = Engine { values, wrap };
    let multicd = cd_times.len() > 1;
    let none = HashMap::new();

    let track_idx = lines.iter().position(|l| l.has("Trk") || l.has("N"));
    let cont_idx = track_idx.and_then(|i| {
        let next = lines.get(i + 1)?;
        let tags: Vec<Tag> = next.tags().collect();
        (tags.len() == 1 && tags[0].name() == "Trk").then_some(i + 1)
    });
    let cd_time_idx = lines.iter().position(|l| l.has("TptCTT#"));
    let footer: Vec<usize> = match (track_idx, cd_time_idx) {
        (Some(t), Some(c)) if c > t => ((cont_idx.unwrap_or(t) + 1)..=c).collect(),
        (_, Some(c)) => vec![c],
        _ => vec![],
    };

    let mut out: Vec<String> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if Some(i) == cont_idx {
            continue;
        }
        if line.has("Ldate") && values.get("Ldate").is_none_or(|v| v.trim().is_empty()) {
            continue;
        }
        if Some(i) == track_idx {
            let cont = cont_idx.map(|c| &lines[c]);
            let cds: Vec<u32> = {
                let mut v: Vec<u32> = tracks.iter().map(|t| t.cd).collect();
                v.dedup();
                v
            };
            for (n, cd) in cds.iter().enumerate() {
                if multicd {
                    if n > 0 {
                        out.push(eng.blank_line(line));
                    }
                    // header "CDn:" at the track number column, borders kept
                    let col = line
                        .items
                        .iter()
                        .find_map(|(c, it)| matches!(it, Item::Tag(t) if t.name() == "N" || t.name() == "Trk").then_some(*c))
                        .unwrap_or(0);
                    out.push(eng.text_line(line, col, &format!("CD{cd}:")));
                }
                for t in tracks.iter().filter(|t| t.cd == *cd) {
                    let mut ov: HashMap<&str, String> = HashMap::new();
                    ov.insert("N", t.number.clone());
                    ov.insert("Trk", t.name.clone());
                    for (k, v) in &t.times {
                        ov.insert(k, v.clone());
                    }
                    out.extend(eng.render_line(line, &ov, cont));
                }
                if multicd {
                    // the lines from the tracklist down to #TptCTT# (e.g. a "-------" rule) close every CD
                    for &fi in &footer {
                        let mut ov: HashMap<&str, String> = HashMap::new();
                        ov.insert("TptCTT#", cd_times.get(n).cloned().unwrap_or_default());
                        out.extend(eng.render_line(&lines[fi], &ov, None));
                    }
                }
            }
            continue;
        }
        if multicd && footer.contains(&i) {
            continue;
        }
        if Some(i) == cd_time_idx {
            let mut ov: HashMap<&str, String> = HashMap::new();
            ov.insert("TptCTT#", cd_times.first().cloned().unwrap_or_default());
            out.extend(eng.render_line(line, &ov, None));
            continue;
        }
        out.extend(eng.render_line(line, &none, None));
    }
    unknown.sort();
    unknown.dedup();
    Rendered { text: out.join("\r\n") + "\r\n", unknown_tags: unknown }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vals(pairs: &[(&'static str, &str)]) -> Values {
        pairs.iter().map(|(k, v)| (*k, v.to_string())).collect()
    }

    #[test]
    fn keeps_border_column() {
        let skl = "│  Artist: #Artist                │";
        let r = render(skl, &vals(&[("Artist", "Somebody")]), &[], &[], true);
        let line = r.text.lines().next().unwrap();
        assert_eq!(line.chars().count(), skl.chars().count());
        assert!(line.contains("Artist: Somebody"));
    }

    #[test]
    fn right_aligned_suffix() {
        let skl = "│        Size# MB │";
        let r = render(skl, &vals(&[("Size#", "123.45")]), &[], &[], true);
        let line = r.text.lines().next().unwrap();
        assert!(line.contains("123.45 MB"), "{line}");
        assert_eq!(line.chars().count(), skl.chars().count());
    }

    #[test]
    fn centered() {
        let skl = "│          #Release           │";
        let r = render(skl, &vals(&[("Release", "AB")]), &[], &[], true);
        let line = r.text.lines().next().unwrap();
        assert_eq!(line.chars().count(), skl.chars().count());
        let left = line.find("AB").unwrap();
        let chars: Vec<char> = line.chars().collect();
        let pos = chars.iter().position(|&c| c == 'A').unwrap();
        assert!(left > 0 && (pos as isize - 15).abs() <= 1, "{line}");
    }

    #[test]
    fn tracklist_wrap_and_cds() {
        let skl = "│ #N.#Trk                  [#Ptit] │\n│     #Trk                         │\n│                         #TptCTT# │";
        let mut times = HashMap::new();
        times.insert("Ptit", "03:21".to_string());
        let tracks = vec![
            TrackRow { cd: 1, number: "01".into(), name: "Short".into(), times: times.clone() },
            TrackRow { cd: 2, number: "01".into(), name: "A much longer track title here".into(), times },
        ];
        let r = render(skl, &Values::new(), &tracks, &["10:00".into(), "20:00".into()], true);
        let lines: Vec<&str> = r.text.lines().collect();
        assert!(lines.iter().any(|l| l.contains("CD1:")), "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains("01.Short") && l.contains("[03:21]")), "{lines:#?}");
        assert!(lines.iter().any(|l| l.contains("20:00")), "{lines:#?}");
        let w = "│ #N.#Trk                  [#Ptit] │".chars().count();
        for l in &lines {
            if l.ends_with('│') {
                assert_eq!(l.chars().count(), w, "{l}");
            }
        }
    }

    #[test]
    fn ldate_line_removed() {
        let r = render("a\nLive: #Ldate\nb", &Values::new(), &[], &[], true);
        assert_eq!(r.text, "a\r\nb\r\n");
    }
}
