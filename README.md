# Muzak Releaser

A Rust rebuild of **MorGoTH's MP3Releaser** (1998–2014, last version 3.5.2), the classic
scene tagger: it turns a folder of MP3/FLAC/OGG/MPC files into a uniform release with clean
tags, scene file names, an `.nfo` made from an `.skl` template, an `.sfv` and an `.m3u`.

Runs on Windows and Linux (Debian, Ubuntu). The GUI has a theme setting:
**System** (follows the OS), **Light** or **Dark**.

The original is a closed Delphi program. This version is new code written from the tool's
public changelogs, its `generic.skl` and how it behaved, not from its source.

![Dark theme, tracks](docs/screenshot-dark.png)
![Light theme, NFO preview](docs/screenshot-light.png)

## Programs

| Binary | What |
|---|---|
| `muzak-releaser-gui` | The window: release form, tracks, NFO preview, settings, log. Drop a folder on it, or pass one: `muzak-releaser-gui <folder>` |
| `muzak-releaser` | Command line: `scan`, `nfo`, `release`, `verify`, `config` |

```
muzak-releaser scan    <folder> [form options]   # show names it would use
muzak-releaser nfo     <folder> [form options]   # print the .nfo
muzak-releaser release <folder> [form options] --dry-run
muzak-releaser release <folder> [form options]   # tag, rename, write nfo/sfv/m3u, rename folder
muzak-releaser release <folder> --rename-only    # renamer mode: no nfo/sfv/m3u
muzak-releaser verify  <file.sfv>
muzak-releaser config --init                     # write the default settings file
```

Form options: `--artist --album --year --genre --style --label --catno --catno-in-name
--source WEB --language DE --country --add EP --add Promo --special "Deluxe Edition"
--flag PROPER --internal --type Single --live-date 2014-12-14 --street-date --notes "..."|@file
--comment --url2 --name <override> --group --skl <file> --form release.toml`.

## What it does

* **Scan**: reads tags and audio properties (lofty), MPEG mode, Xing/Info/VBRI and the LAME
  tag (VBR and encoder), finds multi-CD releases from `CD1`/`Disc 2` folders, disc-number tags,
  or `1-01`/`101` file names, and picks up covers, `.cue` files and old `.nfo/.sfv/.m3u`.
  VA is detected when several artists appear without an album artist.
* **Release name**: `Artist-Album_(Special)-(CATNO)-2CD-ADDITIONS-LANG-SOURCE-FLAGS-YEAR-GROUP`.
  CD and EN are left out; a liveset date replaces the year (`SAT-12-14-2014`); OST/MAG put
  that word first; `_INT` goes behind the group. The name can be edited by hand.
* **File names**: `01-artist-title.mp3` (`101-...` for flat multi-CD), group tag optional;
  `00-artist-album-...-year-grp.nfo/.sfv/.m3u`; covers `00-...-front-grp.jpg`.
  Umlauts and other characters go through an editable replacement table
  (`ä→ae`, `&→and` ...), then transliteration; only `A-Z a-z 0-9 _ . ( ) -` remain.
* **Tags**: MP3 gets ID3v2.3 (or 2.4) plus ID3v1.1, APE removed; track `n/total`, disc,
  publisher, catalog number, encoded-by; other ID3v2 frames are kept. FLAC/OGG get Vorbis
  comments (ID3 removed from FLAC, optional picture removal, a genre is required). MPC gets APEv2.
* **.nfo**: CP437, rendered from an `.skl` template (see below). A default template is built
  in; any `.skl` of the original tool works too.
* **.sfv**: CRC32 after tagging, with the classic size/date comment block (optional).
* **.m3u**: per CD, plus a root "super" `.m3u` for multi-CD releases.
* Covers: EXIF/IPTC removed (optional), renamed by kind (front, back, cd, inlay ...).
* The personal release counter (`#Rc`) goes up with every release.

## .skl templates

Every `#Tag` is replaced; text after a value stays in its column, so box borders line up.

| Tag | Value |
|---|---|
| `#Release` `#Releasenc` `#RName` | release name (`#Release` centered) |
| `#Artist` `#Album` `#Albwthadd` | artist, album, album with special/additions |
| `#Url` `#CntUrl` `#2ndUrl` | group URL (`#CntUrl` centered), buy URL |
| `#Rip` `#Sup` `#Grab` `#Enc` | ripper, supplier, grabber, encoder |
| `#Genre` `#Style` `#Subgenre` | genre, style |
| `#Year` `#Y` `#Rdate` `#Sdate` `#Ldate` | year, release / street / liveset date (`#Ldate` line removed when empty) |
| `#Br` `#Hz` `#10Hz` `#Mode` `#Format` | bitrate (avg. for VBR), kHz, Hz, channel mode, MP3/FLAC |
| `#Tn` `#Sn` | number of tracks, tracks per CD |
| `#Cpti` `#hhhCpti` `#Tpti` `#hhhTpti` `Tpti#` | playtime per CD / total (`Tpti#` right aligned) |
| `#Size` `Size#` | size (MB/GB) / size in MB right aligned |
| `#Company` `#Catnr` `#Language` `#Country` `#Typ` `#Source` | label, catalog number ... |
| `#Rc` `#Rnotes` `#Gnews` `#RelWith` | counter, release notes, group news, program version |
| `#N.#Trk ... [#Ptit]` | the tracklist line, repeated per track; a following line with only `#Trk` is used for wrapped names |
| `#TptCTT#` | playtime of one CD; in multi-CD releases the lines from the tracklist to this tag close every CD |

Dates use the original's Delphi format letters (`yyyy-mm-dd`, `dd.mm.yyyy`, `mmmm` ...).

## Settings

`%APPDATA%\muzak-releaser\config.toml` on Windows, `~/.config/muzak-releaser/config.toml`
on Linux; `MUZAK_RELEASER_CONFIG` points elsewhere. Everything is also in the GUI's Settings tab:
group tag and URL, people, case of folder/file/nfo names and tags, group tag on files or
meta files, ID3v1/ID3v2.3, track n/total, multi-CD numbering, FLAC pictures, sfv comments,
super m3u, cover EXIF, VBR prefix, decimal separator, date formats, name length warning,
replacement table, theme.

## Download

Windows and Linux (x86-64) builds are on the
[releases page](https://github.com/Taoism/muzak-releaser/releases): unpack and run, nothing
to install.

## Build

Needs Rust 1.95 or newer.

```
cargo build --release
```

`linux-build.sh` builds and tests a copy of the tree under `~/build` (handy from WSL);
`linux-test.sh <folder>` releases a copy of a test folder and checks the `.sfv`.

Linux needs the usual desktop libraries at run time (X11 or Wayland, OpenGL, xkbcommon).
The folder picker uses the XDG desktop portal; without one, type or drop the folder.

## Not (yet) done

CUE-sheet mode, Lyrics3, mp3-CRC and the old update check are not part of this version.

## License

MIT, see `LICENSE`. The bundled NFO font keeps its own license (CC BY-SA 4.0).

## Credits

* MorGoTH for the original MP3Releaser and its later maintainers (kifoth.de).
* NFO preview font: PxPlus IBM VGA 8x16 from VileR's
  [Ultimate Oldschool PC Font Pack](https://int10h.org/oldschool-pc-fonts/), CC BY-SA 4.0
  (`assets/PxPlus_IBM_VGA_8x16.LICENSE.txt`).
