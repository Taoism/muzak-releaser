//! Minimal MPEG audio frame + Xing/Info/VBRI/LAME header parser.
//! lofty gives duration and bitrate; this adds VBR detection and the encoder
//! string that the releaser shows in #Br and #Enc.

use std::io::{Read, Seek, SeekFrom};

#[derive(Debug, Clone, Default)]
pub struct MpegInfo {
    pub vbr: bool,
    /// e.g. "LAME3.100" from the LAME tag.
    pub encoder: Option<String>,
    /// Bytes of non-audio data in front of the first frame (after ID3v2).
    pub junk_before_audio: u64,
    /// "Stereo", "Joint Stereo", "Dual Channel", "Mono".
    pub mode: String,
}

fn id3v2_size(head: &[u8]) -> u64 {
    if head.len() >= 10 && &head[0..3] == b"ID3" {
        let s = ((head[6] as u64 & 0x7f) << 21)
            | ((head[7] as u64 & 0x7f) << 14)
            | ((head[8] as u64 & 0x7f) << 7)
            | (head[9] as u64 & 0x7f);
        let footer = if head[5] & 0x10 != 0 { 10 } else { 0 };
        10 + s + footer
    } else {
        0
    }
}

fn frame_ok(h: &[u8]) -> bool {
    h.len() >= 4
        && h[0] == 0xFF
        && h[1] & 0xE0 == 0xE0
        && (h[1] >> 3) & 3 != 1 // version reserved
        && (h[1] >> 1) & 3 != 0 // layer reserved
        && (h[2] >> 4) != 0xF // bad bitrate
        && (h[2] >> 2) & 3 != 3 // bad sample rate
}

pub fn read_info(path: &std::path::Path) -> std::io::Result<MpegInfo> {
    let mut f = std::fs::File::open(path)?;
    let mut head = [0u8; 10];
    let n = f.read(&mut head)?;
    let start = id3v2_size(&head[..n]);
    f.seek(SeekFrom::Start(start))?;
    let mut buf = vec![0u8; 128 * 1024];
    let n = f.read(&mut buf)?;
    buf.truncate(n);

    let mut info = MpegInfo::default();
    let Some(pos) = (0..buf.len().saturating_sub(4)).find(|&i| frame_ok(&buf[i..])) else {
        return Ok(info);
    };
    info.junk_before_audio = pos as u64;
    let h = &buf[pos..];
    let version_bits = (h[1] >> 3) & 3; // 3 = MPEG1
    let mono = (h[3] >> 6) == 3;
    info.mode = match h[3] >> 6 {
        0 => "Stereo",
        1 => "Joint Stereo",
        2 => "Dual Channel",
        _ => "Mono",
    }
    .into();
    let side = match (version_bits == 3, mono) {
        (true, false) => 32,
        (true, true) => 17,
        (false, false) => 17,
        (false, true) => 9,
    };
    let xing_at = 4 + side;
    if h.len() > xing_at + 4 {
        let tag = &h[xing_at..xing_at + 4];
        if tag == b"Xing" || tag == b"Info" {
            info.vbr = tag == b"Xing";
            // LAME tag sits 120 bytes after the Xing id
            let lame_at = xing_at + 120;
            if h.len() > lame_at + 9 {
                let raw = &h[lame_at..lame_at + 9];
                if raw.iter().take(4).all(u8::is_ascii_alphabetic) {
                    let s: String = raw.iter().take_while(|b| b.is_ascii_graphic()).map(|&b| b as char).collect();
                    info.encoder = Some(s);
                    // LAME vbr method nibble: 1 = CBR, 8 = CBR 2-pass; others VBR/ABR
                    if h.len() > lame_at + 10 {
                        let method = h[lame_at + 9] & 0x0f;
                        if method != 0 {
                            info.vbr = !(method == 1 || method == 8);
                        }
                    }
                }
            }
        }
    }
    // VBRI (Fraunhofer) sits 32 bytes after the frame header
    if h.len() > 36 && &h[36..40] == b"VBRI" {
        info.vbr = true;
    }
    Ok(info)
}

/// "LAME3.100" -> "LAME 3.100"
pub fn pretty_encoder(raw: &str) -> String {
    if let Some(i) = raw.find(|c: char| c.is_ascii_digit()) {
        let (a, b) = raw.split_at(i);
        if !a.is_empty() && !a.ends_with(' ') {
            return format!("{a} {b}");
        }
    }
    raw.to_string()
}
