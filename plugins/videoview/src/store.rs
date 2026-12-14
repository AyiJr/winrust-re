//! Step 1.5. `videoview.txt` and `videoview-resume.txt` (PLAN 3.5): parse and format `Settings` and `Resume` lines, the 500-line cap, the
//! resume rule (`rule::RESUME_MARGIN`), an atomic write (a temporary file, then a rename). Paths are handed in; the real ones are resolved in `main`.
//!
//! Both files are plain text, as everything in the fork. Settings are `key=value` lines: unknown keys are ignored, a missing or unreadable
//! value is the default of its own key, so a file from another version, or one edited by hand into nonsense, never costs the other settings.
//! The resume file is one tab-separated line per file, newest first, the path last (it can hold anything a name can):
//! `seconds TAB duration TAB size TAB modified TAB audio TAB sub TAB sub_delay TAB path`, where `sub` is empty (none), `track:<id>` (a track
//! of the file) or `file:<path>` (a subtitle file beside it).
use std::io;
use std::path::{Path, PathBuf};

use crate::types::{Aspect, Resume, Secs, Settings, Side, SubSize, SubSource, rule};

/// The resume file keeps this many files, the newest ones.
pub const RESUME_CAP: usize = 500;

// ---------------------------------------------------------------------------------------------------------------------
// settings

fn flag(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// The settings of a `videoview.txt`. Anything missing or unreadable is the default's.
pub fn parse_settings(text: &str) -> Settings {
    let mut s = Settings::default();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match k.as_str() {
            "volume" => {
                if let Ok(n) = v.parse::<i64>() {
                    s.volume = n.clamp(0, 100) as u8;
                }
            }
            "mute" => s.mute = flag(v).unwrap_or(s.mute),
            "sub_size" => {
                s.sub_size = match v.to_ascii_lowercase().as_str() {
                    "small" => SubSize::Small,
                    "medium" => SubSize::Medium,
                    "large" => SubSize::Large,
                    _ => s.sub_size,
                }
            }
            "ambient" => s.ambient = flag(v).unwrap_or(s.ambient),
            "aspect" => {
                s.aspect = match v.to_ascii_lowercase().as_str() {
                    "fit" => Aspect::Fit,
                    "fill" => Aspect::Fill,
                    _ => s.aspect,
                }
            }
            "autoplay" => s.autoplay = flag(v).unwrap_or(s.autoplay),
            "remaining" => s.remaining = flag(v).unwrap_or(s.remaining),
            "side" => {
                s.side = match v.to_ascii_lowercase().as_str() {
                    "none" => None,
                    "queue" => Some(Side::Queue),
                    "details" => Some(Side::Details),
                    _ => s.side,
                }
            }
            _ => {}
        }
    }
    s
}

/// The text of a `videoview.txt` for `s`.
pub fn format_settings(s: &Settings) -> String {
    let b = |v: bool| u8::from(v);
    let size = match s.sub_size {
        SubSize::Small => "small",
        SubSize::Medium => "medium",
        SubSize::Large => "large",
    };
    let aspect = match s.aspect {
        Aspect::Fit => "fit",
        Aspect::Fill => "fill",
    };
    let side = match s.side {
        None => "none",
        Some(Side::Queue) => "queue",
        Some(Side::Details) => "details",
    };
    format!(
        "volume={}\nmute={}\nsub_size={size}\nambient={}\naspect={aspect}\nautoplay={}\nremaining={}\nside={side}\n",
        s.volume,
        b(s.mute),
        b(s.ambient),
        b(s.autoplay),
        b(s.remaining)
    )
}

// ---------------------------------------------------------------------------------------------------------------------
// resume positions

/// A path that cannot sit in a line of the file (a line break): such a file is not remembered.
fn fits_a_line(p: &Path) -> bool {
    !p.to_string_lossy().contains(['\n', '\r'])
}

/// The `sub` column; a subtitle file whose path cannot be kept (a tab or a line break in it) is written as none.
fn sub_column(sub: Option<&SubSource>) -> String {
    match sub {
        Some(SubSource::Embedded(id)) => format!("track:{id}"),
        Some(SubSource::File(p)) if fits_a_line(p) && !p.to_string_lossy().contains('\t') => format!("file:{}", p.to_string_lossy()),
        _ => String::new(),
    }
}

fn parse_sub(col: &str) -> Option<SubSource> {
    if let Some(id) = col.strip_prefix("track:") {
        id.parse().ok().map(SubSource::Embedded)
    } else {
        col.strip_prefix("file:").filter(|p| !p.is_empty()).map(|p| SubSource::File(PathBuf::from(p)))
    }
}

/// The lines of a `videoview-resume.txt`, newest first, at most `RESUME_CAP`; a line that cannot be read is skipped.
pub fn parse_resume(text: &str) -> Vec<Resume> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let mut c = line.splitn(8, '\t');
            let seconds = c.next()?.trim().parse::<Secs>().ok()?;
            let duration = c.next()?.trim().parse::<Secs>().ok()?;
            let size = c.next()?.trim().parse().ok()?;
            let modified = c.next()?.trim().parse().ok()?;
            let audio = c.next()?.trim().parse().ok()?;
            let sub = parse_sub(c.next()?);
            let sub_delay = c.next()?.trim().parse::<Secs>().ok()?;
            let path = c.next().filter(|p| !p.is_empty())?;
            (seconds.is_finite() && duration.is_finite() && sub_delay.is_finite()).then(|| Resume {
                path: PathBuf::from(path),
                seconds,
                duration,
                size,
                modified,
                audio,
                sub,
                sub_delay,
            })
        })
        .take(RESUME_CAP)
        .collect()
}

/// The text of a `videoview-resume.txt` for `list` (the first `RESUME_CAP` of it); a file whose path has a line break in it is left out.
pub fn format_resume(list: &[Resume]) -> String {
    let mut out = String::new();
    for r in list.iter().filter(|r| fits_a_line(&r.path)).take(RESUME_CAP) {
        out.push_str(&format!(
            "{:.3}\t{:.3}\t{}\t{}\t{}\t{}\t{:.1}\t{}\n",
            r.seconds,
            r.duration,
            r.size,
            r.modified,
            r.audio,
            sub_column(r.sub.as_ref()),
            r.sub_delay,
            r.path.to_string_lossy()
        ));
    }
    out
}

fn same(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

/// Records where a file was left: the newest goes first, an older line of the same file goes away, and the list stays within the cap.
pub fn remember(list: &mut Vec<Resume>, r: Resume) {
    list.retain(|x| !same(&x.path, &r.path));
    list.insert(0, r);
    list.truncate(RESUME_CAP);
}

/// Forgets a file: it ended, so the next time it starts from the beginning (`VP:350`).
pub fn forget(list: &mut Vec<Resume>, path: &Path) {
    list.retain(|x| !same(&x.path, path));
}

/// Whether a file left at `seconds` of `duration` is taken up again: `RESUME_MARGIN < seconds < duration - RESUME_MARGIN` (`VP:358`), so
/// a file left at its start or almost at its end begins at the beginning.
pub fn worth_resuming(seconds: Secs, duration: Secs) -> bool {
    seconds > rule::RESUME_MARGIN && seconds < duration - rule::RESUME_MARGIN
}

/// Where to start the file `path`, which is `size` bytes and was last written at `modified`: its remembered line if it is the same file
/// (size and write time agree; another file under the same name does not inherit it) and the rule allows. A file of the same size and
/// write time has the duration the line recorded, so that one is judged, and the probe need not have finished.
pub fn resume_point<'a>(list: &'a [Resume], path: &Path, size: u64, modified: i64) -> Option<&'a Resume> {
    list.iter().find(|r| same(&r.path, path) && r.size == size && r.modified == modified && worth_resuming(r.seconds, r.duration))
}

// ---------------------------------------------------------------------------------------------------------------------
// the disk

/// Writes `text` to `path` so that a crash or a full disk leaves either the old file or the new one: a temporary file in the same
/// folder, then a rename over the target. The folder is made if it is not there.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = PathBuf::from(tmp);
    let done = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// The settings kept at `path`; the defaults when there is no file, or it cannot be read.
pub fn load_settings(path: &Path) -> Settings {
    parse_settings(&std::fs::read_to_string(path).unwrap_or_default())
}

pub fn save_settings(path: &Path, s: &Settings) -> io::Result<()> {
    write_atomic(path, &format_settings(s))
}

/// The resume lines kept at `path`; none when there is no file, or it cannot be read.
pub fn load_resume(path: &Path) -> Vec<Resume> {
    parse_resume(&std::fs::read_to_string(path).unwrap_or_default())
}

pub fn save_resume(path: &Path, list: &[Resume]) -> io::Result<()> {
    write_atomic(path, &format_resume(list))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tmp(PathBuf);

    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("videoview-test-store-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            Tmp(p)
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn resume(name: &str, seconds: Secs) -> Resume {
        Resume { path: PathBuf::from(name), seconds, duration: 100.0, size: 1000, modified: 1_700_000_000, audio: 0, sub: None, sub_delay: 0.0 }
    }

    #[test]
    fn settings_round_trip_through_their_text() {
        let s = Settings {
            volume: 35,
            mute: true,
            sub_size: SubSize::Large,
            ambient: false,
            aspect: Aspect::Fill,
            autoplay: false,
            remaining: true,
            side: Some(Side::Details),
        };
        let text = format_settings(&s);
        assert_eq!(text, "volume=35\nmute=1\nsub_size=large\nambient=0\naspect=fill\nautoplay=0\nremaining=1\nside=details\n");
        assert_eq!(parse_settings(&text), s);
        assert_eq!(parse_settings(&format_settings(&Settings::default())), Settings::default());
        assert_eq!(format_settings(&Settings::default()), "volume=72\nmute=0\nsub_size=medium\nambient=1\naspect=fit\nautoplay=1\nremaining=0\nside=none\n");
    }

    #[test]
    fn a_settings_file_that_is_partly_wrong_loses_only_the_wrong_part() {
        let s = parse_settings("\u{feff}# a note\nvolume = 400\nmute=maybe\nsub_size=Small\nfuture_key=1\nno equals sign\naspect=fill\nside=queue\nautoplay=off\n");
        assert_eq!(s.volume, 100);
        assert!(!s.mute);
        assert_eq!((s.sub_size, s.aspect, s.side, s.autoplay), (SubSize::Small, Aspect::Fill, Some(Side::Queue), false));
        // the rest is the default's
        assert!(s.ambient && !s.remaining);
        assert_eq!(parse_settings("volume=-5").volume, 0);
        assert_eq!(parse_settings("volume=loud").volume, 72);
        assert_eq!(parse_settings(""), Settings::default());
    }

    #[test]
    fn a_resume_line_round_trips_with_its_tabs_and_odd_paths() {
        let r = Resume {
            path: PathBuf::from("D:\\Видео\\Фильм — 1.mp4"),
            seconds: 128.5,
            duration: 768.0,
            size: 4_390_000_000,
            modified: 1_731_450_000,
            audio: 1,
            sub: Some(SubSource::File(PathBuf::from("D:\\Видео\\Фильм — 1.ru.srt"))),
            sub_delay: -0.3,
        };
        let text = format_resume(std::slice::from_ref(&r));
        assert_eq!(text, "128.500\t768.000\t4390000000\t1731450000\t1\tfile:D:\\Видео\\Фильм — 1.ru.srt\t-0.3\tD:\\Видео\\Фильм — 1.mp4\n");
        assert_eq!(parse_resume(&text), vec![r]);
        let t = Resume { sub: Some(SubSource::Embedded(7)), ..resume("a.mp4", 40.0) };
        assert_eq!(format_resume(std::slice::from_ref(&t)), "40.000\t100.000\t1000\t1700000000\t0\ttrack:7\t0.0\ta.mp4\n");
        assert_eq!(parse_resume(&format_resume(std::slice::from_ref(&t))), vec![t]);
    }

    #[test]
    fn what_cannot_be_kept_is_dropped_not_misread() {
        // a subtitle path with a tab would shift the columns: it is written as none; a file with a line break in its name is not written
        let tabbed = Resume { sub: Some(SubSource::File(PathBuf::from("a\tb.srt"))), ..resume("a.mp4", 40.0) };
        let broken = resume("bad\nname.mp4", 40.0);
        let text = format_resume(&[tabbed, broken, resume("c.mp4", 9.0)]);
        assert_eq!(text, "40.000\t100.000\t1000\t1700000000\t0\t\t0.0\ta.mp4\n9.000\t100.000\t1000\t1700000000\t0\t\t0.0\tc.mp4\n");
        // lines that are not lines of the file are skipped, the good ones around them stay
        let junk = "garbage\n1\t2\n\n40.000\t100.000\t1000\t1700000000\t0\t\t0.0\ta.mp4\nx\t100\t1\t1\t0\t\t0\tb.mp4\n";
        let got = parse_resume(junk);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].path, PathBuf::from("a.mp4"));
        // a path may hold a tab: it is the last column, whole
        let tab_path = parse_resume("1.0\t99.0\t5\t6\t0\t\t0\ta\tb.mp4\n");
        assert_eq!(tab_path[0].path, PathBuf::from("a\tb.mp4"));
    }

    #[test]
    fn the_newest_goes_first_and_the_list_stays_within_the_cap() {
        let mut list = Vec::new();
        remember(&mut list, resume("a.mp4", 10.0));
        remember(&mut list, resume("b.mp4", 20.0));
        remember(&mut list, resume("A.MP4", 30.0));
        let names: Vec<_> = list.iter().map(|r| (r.path.to_string_lossy().into_owned(), r.seconds)).collect();
        assert_eq!(names, [("A.MP4".to_string(), 30.0), ("b.mp4".to_string(), 20.0)]);
        forget(&mut list, Path::new("B.mp4"));
        assert_eq!(list.len(), 1);
        for i in 0..520 {
            remember(&mut list, resume(&format!("f{i}.mp4"), 9.0));
        }
        assert_eq!(list.len(), 500);
        assert_eq!(list[0].path, PathBuf::from("f519.mp4"));
        assert_eq!(list[499].path, PathBuf::from("f20.mp4"));
        // the file keeps the cap too, whatever it is handed
        let many: Vec<Resume> = (0..600).map(|i| resume(&format!("g{i}.mp4"), 9.0)).collect();
        assert_eq!(parse_resume(&format_resume(&many)).len(), 500);
    }

    #[test]
    fn a_file_is_resumed_only_between_five_seconds_and_five_before_the_end() {
        assert!(!worth_resuming(5.0, 100.0));
        assert!(worth_resuming(5.1, 100.0));
        assert!(worth_resuming(94.9, 100.0));
        assert!(!worth_resuming(95.0, 100.0));
        assert!(!worth_resuming(0.0, 100.0));
        // a file of ten seconds or less has no such place
        assert!(!worth_resuming(5.0, 10.0));
        assert!(!worth_resuming(50.0, 0.0));
    }

    #[test]
    fn another_file_under_the_same_name_does_not_inherit_a_position() {
        let list = vec![resume("a.mp4", 40.0), resume("b.mp4", 2.0)];
        let p = Path::new("A.mp4");
        assert_eq!(resume_point(&list, p, 1000, 1_700_000_000).map(|r| r.seconds), Some(40.0));
        assert!(resume_point(&list, p, 1001, 1_700_000_000).is_none(), "another size");
        assert!(resume_point(&list, p, 1000, 1_700_000_001).is_none(), "another write time");
        assert!(resume_point(&list, Path::new("b.mp4"), 1000, 1_700_000_000).is_none(), "left at its start");
        assert!(resume_point(&list, Path::new("c.mp4"), 1000, 1_700_000_000).is_none(), "never seen");
        // left within five seconds of the end of its hundred: begins again
        let near_end = vec![resume("a.mp4", 96.0)];
        assert!(resume_point(&near_end, p, 1000, 1_700_000_000).is_none());
    }

    #[test]
    fn the_files_are_written_whole_into_a_folder_that_is_made_on_the_way() {
        let t = Tmp::new("disk");
        let settings = t.0.join("deeper").join("videoview.txt");
        let resume_file = t.0.join("deeper").join("videoview-resume.txt");
        // nothing there yet: defaults
        assert_eq!(load_settings(&settings), Settings::default());
        assert!(load_resume(&resume_file).is_empty());
        let s = Settings { volume: 10, ..Settings::default() };
        save_settings(&settings, &s).unwrap();
        assert_eq!(load_settings(&settings), s);
        let list = vec![resume("a.mp4", 40.0), resume("b.mp4", 50.0)];
        save_resume(&resume_file, &list).unwrap();
        assert_eq!(load_resume(&resume_file), list);
        // a second write replaces the first, and no temporary file stays behind
        save_resume(&resume_file, &list[..1]).unwrap();
        assert_eq!(load_resume(&resume_file), list[..1]);
        let mut left: Vec<String> = std::fs::read_dir(t.0.join("deeper")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["videoview-resume.txt", "videoview.txt"]);
    }

    #[test]
    fn a_failed_write_leaves_the_old_file_and_no_temporary_one() {
        let t = Tmp::new("fail");
        let target = t.0.join("videoview.txt");
        write_atomic(&target, "old").unwrap();
        // a folder in the way of the rename: the write fails, the old text and the folder stay, the temporary file does not
        let blocked = t.0.join("blocked");
        std::fs::create_dir_all(blocked.join("inside")).unwrap();
        assert!(write_atomic(&blocked, "new").is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
        let mut names: Vec<String> = std::fs::read_dir(&t.0).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["blocked", "videoview.txt"]);
    }
}
