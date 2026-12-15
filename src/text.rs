//! Text helpers: CP437 codec, ASCII conversion, scene-safe names, capitalization.

/// Upper half (0x80..=0xFF) of code page 437.
const CP437_HIGH: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', //
    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', //
    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', //
    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐', //
    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', //
    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀', //
    'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', //
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{a0}',
];

/// Decode CP437 bytes (as used by .nfo and .skl files) into a String.
pub fn cp437_decode(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| if b < 0x80 { b as char } else { CP437_HIGH[(b - 0x80) as usize] })
        .collect()
}

/// Encode a String into CP437. Characters with no CP437 form become ASCII
/// approximations, or '?' as a last resort.
pub fn cp437_encode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for ch in s.chars() {
        if (ch as u32) < 0x80 {
            out.push(ch as u8);
        } else if let Some(i) = CP437_HIGH.iter().position(|&c| c == ch) {
            out.push(0x80 + i as u8);
        } else {
            let approx = deunicode::deunicode_char(ch).unwrap_or("?");
            out.extend(approx.bytes().filter(u8::is_ascii));
        }
    }
    out
}

/// Built-in replacement table (umlauts and friends), applied before the
/// generic transliteration. Users can extend it in the config.
pub const DEFAULT_REPLACEMENTS: &[(&str, &str)] = &[
    ("ä", "ae"), ("ö", "oe"), ("ü", "ue"), ("Ä", "Ae"), ("Ö", "Oe"), ("Ü", "Ue"),
    ("ß", "ss"), ("ø", "oe"), ("Ø", "Oe"), ("æ", "ae"), ("Æ", "Ae"), ("å", "aa"),
    ("Å", "Aa"), ("&", "and"), ("+", "and"),
];

/// Replace characters above ASCII 126 using the table, then transliterate the rest.
pub fn to_ascii(s: &str, table: &[(String, String)]) -> String {
    let mut s = s.to_string();
    for (from, to) in table {
        if !from.is_empty() && !from.is_ascii() {
            s = s.replace(from.as_str(), to);
        }
    }
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii() {
            out.push(ch);
        } else {
            out.push_str(deunicode::deunicode_char(ch).unwrap_or(""));
        }
    }
    out
}

/// Text for a .nfo body: anything above ASCII 126 is converted, ASCII kept.
pub fn nfo_safe(s: &str, table: &[(String, String)]) -> String {
    to_ascii(s, table)
}

/// Turn free text into one scene name field: ASCII, spaces to '_', only
/// `A-Za-z0-9_.()` kept, no doubled or edge underscores.
pub fn scene_field(s: &str, table: &[(String, String)]) -> String {
    let mut s = s.to_string();
    for (from, to) in table {
        if from.is_empty() {
            continue;
        }
        // symbols like "&" become a separate word ("Simon_and_Garfunkel"),
        // letters like "ö" are replaced inside the word ("Bjoerk")
        let is_symbol = from.chars().all(|c| !c.is_alphanumeric());
        if is_symbol {
            s = s.replace(from.as_str(), &format!(" {} ", to.trim()));
        } else {
            s = s.replace(from.as_str(), to);
        }
    }
    let ascii = to_ascii(&s, &[]);
    let mut out = String::with_capacity(ascii.len());
    for ch in ascii.chars() {
        match ch {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '.' | '(' | ')' => out.push(ch),
            '\'' | '`' | '"' | '!' | '?' | ',' | ':' | ';' => {}
            '[' | '{' => out.push('('),
            ']' | '}' => out.push(')'),
            _ => out.push('_'),
        }
    }
    // collapse and trim underscores; drop "_." and "._" artefacts
    let mut res = String::with_capacity(out.len());
    for ch in out.chars() {
        if ch == '_' && (res.is_empty() || res.ends_with('_') || res.ends_with('(')) {
            continue;
        }
        if ch == ')' && res.ends_with('_') {
            res.pop();
        }
        res.push(ch);
    }
    while res.ends_with('_') {
        res.pop();
    }
    res.replace("()", "")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Case {
    /// Leave text as entered.
    #[default]
    AsTyped,
    /// Intelligent capitalization: first letter of each word upper,
    /// words already in ALL CAPS (TLC, III) kept.
    Capitalized,
    Lower,
    Upper,
}

impl Case {
    pub const ALL: [Case; 4] = [Case::AsTyped, Case::Capitalized, Case::Lower, Case::Upper];
    pub fn apply(self, s: &str) -> String {
        match self {
            Case::AsTyped => s.to_string(),
            Case::Capitalized => capitalize(s),
            Case::Lower => s.to_lowercase(),
            Case::Upper => s.to_uppercase(),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Case::AsTyped => "like typed",
            Case::Capitalized => "Capitalized",
            Case::Lower => "lowercase",
            Case::Upper => "UPPERCASE",
        }
    }
}

const LOWER_WORDS: &[&str] = &["feat.", "ft.", "vs.", "vs", "featuring", "pres.", "presents"];

/// Intelligent capitalization in the style of the original tool.
pub fn capitalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        let lower = word.to_lowercase();
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        let all_caps = letters.len() > 1 && letters.iter().all(|c| c.is_uppercase());
        let mixed = word.chars().skip(1).any(|c| c.is_uppercase()) && !all_caps;
        if LOWER_WORDS.contains(&lower.as_str()) {
            out.push_str(&lower);
        } else if all_caps || mixed {
            out.push_str(word);
        } else {
            let mut cs = lower.chars();
            // capitalize first alphabetic char (handles "(live" -> "(Live")
            let mut done = false;
            for c in cs.by_ref() {
                if !done && c.is_alphabetic() {
                    out.extend(c.to_uppercase());
                    done = true;
                    // keep e.g. "o'brien" -> "O'brien"; rest stays lower
                } else {
                    out.push(c);
                }
            }
        }
        word.clear();
    };
    for ch in s.chars() {
        if ch.is_whitespace() || ch == '_' || ch == '-' || ch == '/' {
            flush(&mut word, &mut out);
            out.push(ch);
        } else {
            word.push(ch);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Center `s` in `width` columns.
pub fn center(s: &str, width: usize) -> String {
    let len = s.chars().count();
    if len >= width {
        return s.to_string();
    }
    let left = (width - len) / 2;
    format!("{}{}{}", " ".repeat(left), s, " ".repeat(width - len - left))
}

/// Greedy word wrap to `width` columns; very long words are hard-split.
pub fn wrap(s: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in s.split_whitespace() {
        let mut word = word.to_string();
        while word.chars().count() > width {
            if !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
            }
            let head: String = word.chars().take(width).collect();
            word = word.chars().skip(width).collect();
            lines.push(head);
        }
        let need = if cur.is_empty() { word.chars().count() } else { cur.chars().count() + 1 + word.chars().count() };
        if need > width && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(&word);
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// "nnn:ss" (minutes can exceed 59) with optional leading zero.
pub fn fmt_mmss(secs: u64, leading_zero: bool) -> String {
    let m = secs / 60;
    let s = secs % 60;
    if leading_zero { format!("{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// "hh:nn:ss".
pub fn fmt_hhmmss(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cp437_roundtrip() {
        let s = "│ Ä █ ░ hello";
        assert_eq!(cp437_decode(&cp437_encode(s)), s);
    }

    #[test]
    fn scene_fields() {
        let t: Vec<(String, String)> =
            DEFAULT_REPLACEMENTS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        assert_eq!(scene_field("Björk", &t), "Bjoerk");
        assert_eq!(scene_field("Simon & Garfunkel", &t), "Simon_and_Garfunkel");
        assert_eq!(scene_field("Don't Stop (Radio Edit)", &t), "Dont_Stop_(Radio_Edit)");
        assert_eq!(scene_field("  A  -  B  ", &t), "A_B");
        assert_eq!(scene_field("Café del Mar Vol. 5", &t), "Cafe_del_Mar_Vol._5");
    }

    #[test]
    fn capitalization() {
        assert_eq!(capitalize("hello world feat. TLC"), "Hello World feat. TLC");
        assert_eq!(capitalize("rocky III (live version)"), "Rocky III (Live Version)");
        assert_eq!(capitalize("McCartney"), "McCartney");
    }

    #[test]
    fn wrapping() {
        assert_eq!(wrap("aaa bbb ccc", 7), vec!["aaa bbb", "ccc"]);
    }
}
