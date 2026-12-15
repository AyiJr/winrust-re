//! Настройки, правила и история в %APPDATA%\rtaskmgr (обычные текстовые файлы).
use std::{collections::BTreeMap, fs, io::Write, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RuleAct {
    Lower,  // понизить приоритет
    Notify, // только уведомить
}

#[derive(Clone, PartialEq, Debug)]
pub struct Rule {
    pub proc: String, // имя процесса в нижнем регистре
    pub cpu: f32,     // порог, % от всех ядер
    pub secs: u32,    // сколько секунд подряд выше порога
    pub act: RuleAct,
    pub hits: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub view: usize,
    pub sort: usize,
    pub desc: bool,
    pub pos: (i32, i32),
    pub size: (u32, u32),
    pub to_tray: bool,
    pub tray_asked: bool, // the first close asked "tray or quit?"; until then closing quits, like the stock one
    pub theme: u8, // 0 светлая, 1 тёмная, 2 как в системе
    pub etw: bool, // сеть по процессам (нужен администратор), по умолчанию выключено
    pub gpu_temp_always: bool, // читать температуру GPU и вне страницы GPU (может будить видеокарту ноутбука)
    /// The column widths the user dragged, by the page's number (as `view`), in logical px; 0 for the column that takes what is left.
    pub colw: BTreeMap<usize, Vec<f32>>,
    pub rules: Vec<Rule>,
    /// The lines started with "Run new task", the last one first (see [`remember`]).
    pub run: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { view: 0, sort: 2, desc: true, pos: (150, 60), size: (1000, 740), to_tray: false, tray_asked: false, theme: 2, etw: false, gpu_temp_always: false, colw: BTreeMap::new(), rules: vec![], run: vec![] }
    }
}

/// How many lines of "Run new task" are kept.
pub const RUN_MAX: usize = 8;

/// `line` at the top of the list: no line twice (in any case), and at most [`RUN_MAX`].
pub fn remember(list: &mut Vec<String>, line: &str) {
    let (line, low) = (line.trim(), line.trim().to_lowercase());
    if line.is_empty() {
        return;
    }
    list.retain(|l| l.to_lowercase() != low);
    list.insert(0, line.to_string());
    list.truncate(RUN_MAX);
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("rtaskmgr")
}

pub fn render(s: &Settings) -> String {
    let mut t = format!(
        "view={}\npsort={}\ndesc={}\nx={}\ny={}\nw={}\nh={}\nto_tray={}\ntray_asked={}\ntheme={}\netw={}\ngputemp={}\n",
        s.view, s.sort, s.desc as u8, s.pos.0, s.pos.1, s.size.0, s.size.1, s.to_tray as u8, s.tray_asked as u8, s.theme, s.etw as u8, s.gpu_temp_always as u8
    );
    for (p, ws) in &s.colw {
        t += &format!("colw={p}:{}\n", ws.iter().map(f32::to_string).collect::<Vec<_>>().join(","));
    }
    for r in &s.rules {
        t += &format!("rule={}|{}|{}|{}|{}\n", r.proc, r.cpu, r.secs, if r.act == RuleAct::Lower { "lower" } else { "notify" }, r.hits);
    }
    for l in &s.run {
        t += &format!("run={l}\n");
    }
    t
}

pub fn parse(text: &str) -> Settings {
    let mut s = Settings::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "view" => s.view = v.parse().unwrap_or(s.view),
            "psort" => s.sort = v.parse().unwrap_or(s.sort), // «sort» из версии v1 имел другой смысл — не читаем
            "desc" => s.desc = v == "1",
            "x" => s.pos.0 = v.parse().unwrap_or(s.pos.0),
            "y" => s.pos.1 = v.parse().unwrap_or(s.pos.1),
            "w" => s.size.0 = v.parse().unwrap_or(s.size.0),
            "h" => s.size.1 = v.parse().unwrap_or(s.size.1),
            "to_tray" => s.to_tray = v == "1",
            "tray_asked" => s.tray_asked = v == "1",
            "theme" => s.theme = v.parse().unwrap_or(2).min(2),
            "etw" => s.etw = v == "1",
            "gputemp" => s.gpu_temp_always = v == "1",
            "colw" => {
                // a line with anything but numbers in it is dropped whole: a shorter list would be another page's
                if let Some((p, ws)) = v.split_once(':')
                    && let (Ok(p), Ok(ws)) = (p.parse(), ws.split(',').map(str::parse::<f32>).collect::<Result<Vec<_>, _>>())
                    && ws.iter().all(|w| w.is_finite())
                {
                    s.colw.insert(p, ws);
                }
            }
            "rule" => {
                let p: Vec<&str> = v.split('|').collect();
                if let [name, cpu, secs, act, hits] = p[..]
                    && let (Ok(cpu), Ok(secs)) = (cpu.parse(), secs.parse()) {
                        s.rules.push(Rule {
                            proc: name.to_string(),
                            cpu,
                            secs,
                            act: if act == "lower" { RuleAct::Lower } else { RuleAct::Notify },
                            hits: hits.parse().unwrap_or(0),
                        });
                    }
            }
            "run" if !v.trim().is_empty() && s.run.len() < RUN_MAX => s.run.push(v.trim().to_string()),
            _ => {}
        }
    }
    // защита от мусора в файле: окно не должно быть крошечным или улетать за экран
    s.size = (s.size.0.clamp(640, 4000), s.size.1.clamp(480, 3000));
    s.pos = (s.pos.0.clamp(-200, 6000), s.pos.1.clamp(-50, 4000));
    s
}

pub fn load() -> Settings {
    fs::read_to_string(dir().join("settings.ini")).map(|t| parse(&t)).unwrap_or_default()
}

pub fn save(s: &Settings) {
    let _ = fs::create_dir_all(dir());
    let _ = fs::write(dir().join("settings.ini"), render(s));
}

// ---------- история: одна строка в минуту, поля через ';' ----------
fn hist_path() -> PathBuf {
    dir().join("history.csv")
}

pub fn append_history(line: &str) {
    let _ = fs::create_dir_all(dir());
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(hist_path()) {
        let _ = writeln!(f, "{line}");
    }
}

/// Оставляет в файле последние `max` строк (≈ 7 суток при max = 10080).
pub fn trim_history(max: usize) {
    let Ok(t) = fs::read_to_string(hist_path()) else { return };
    let lines: Vec<&str> = t.lines().collect();
    if lines.len() > max {
        let _ = fs::write(hist_path(), lines[lines.len() - max..].join("\n") + "\n");
    }
}

/// Deletes the history file (the program's own): the usage history starts again from empty.
pub fn clear_history() {
    let _ = fs::remove_file(hist_path());
}

/// Последние `limit` записей, новые сверху.
pub fn read_history(limit: usize) -> Vec<Vec<String>> {
    let t = fs::read_to_string(hist_path()).unwrap_or_default();
    t.lines().rev().take(limit).map(|l| l.split(';').map(str::to_string).collect()).filter(|r: &Vec<String>| r.len() >= 6).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let mut s = Settings { view: 3, sort: 5, theme: 1, etw: true, gpu_temp_always: true, desc: false, to_tray: true, tray_asked: true, ..Default::default() };
        s.rules.push(Rule { proc: "chrome.exe".into(), cpu: 50.0, secs: 60, act: RuleAct::Lower, hits: 2 });
        s.colw.insert(0, vec![0.0, 164.5, 88.0]);
        s.colw.insert(5, vec![200.0]);
        assert_eq!(parse(&render(&s)), s);
        assert!(parse("colw=0:120,wide\ncolw=x:1\ncolw=1:NaN\ncolw=7").colw.is_empty(), "a width line that is not numbers is not read");
    }

    #[test]
    fn the_run_history_is_newest_first_without_doubles_and_comes_back_from_the_file() {
        let mut s = Settings::default();
        for i in 0..10 {
            remember(&mut s.run, &format!("cmd /k set a={i}"));
        }
        assert_eq!((s.run.len(), s.run[0].as_str(), s.run[7].as_str()), (RUN_MAX, "cmd /k set a=9", "cmd /k set a=2"));
        remember(&mut s.run, "  CMD /K set A=5 ");
        remember(&mut s.run, " ");
        assert_eq!((s.run.len(), s.run[0].as_str()), (RUN_MAX, "CMD /K set A=5"), "the same line in another case moved to the top");
        assert_eq!(s.run.iter().filter(|l| l.eq_ignore_ascii_case("cmd /k set a=5")).count(), 1);
        remember(&mut s.run, r#""C:\Program Files\x|y.exe" %TEMP% привет"#);
        assert_eq!(parse(&render(&s)), s);
        // a line of a later version, an empty one and too many
        assert_eq!(parse("run=\nrunx=1\nrun=a=b\nfuture=3").run, vec!["a=b"]);
        assert_eq!(parse(&"run=x\n".repeat(30)).run.len(), RUN_MAX);
    }

    #[test]
    fn garbage_is_clamped_and_ignored() {
        let s = parse("w=1\nh=99999\nx=-99999\nrule=bad\nnonsense\nview=abc");
        assert_eq!(s.size, (640, 3000));
        assert_eq!(s.pos.0, -200);
        assert!(s.rules.is_empty());
        assert_eq!(s.view, 0);
    }
}
