//! Finding the shells of the machine: PowerShell 7 (on PATH or registered under App Paths), Windows PowerShell and Command Prompt (in the
//! system folder) and the WSL distributions (`wsl.exe -l -q`). What touches the machine is behind [`Probe`], so the order and the names of
//! the list are tested with a made-up one.
use std::path::PathBuf;

use super::backend::{Kind, Profile};

pub trait Probe {
    /// The first `exe` of the PATH, as a command prompt would find it.
    fn on_path(&self, exe: &str) -> Option<PathBuf>;
    /// What `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\<exe>` says (the Store's and the installer's PowerShell 7).
    fn app_path(&self, exe: &str) -> Option<PathBuf>;
    /// `C:\Windows\System32`.
    fn system_dir(&self) -> PathBuf;
    fn exists(&self, p: &std::path::Path) -> bool;
}

/// Windows PowerShell and Command Prompt always exist on a Windows; PowerShell 7 and WSL only where they were installed.
#[must_use]
pub fn detect(p: &dyn Probe) -> Vec<Profile> {
    let sys = p.system_dir();
    let mut out = Vec::new();
    let pwsh = p.on_path("pwsh.exe").or_else(|| p.app_path("pwsh.exe")).filter(|x| p.exists(x));
    if let Some(exe) = pwsh {
        out.push(Profile { kind: Kind::Pwsh, name: "PowerShell 7".into(), short: "pwsh".into(), exe, distro: None });
    }
    let ps = sys.join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    let ps = if p.exists(&ps) { ps } else { p.on_path("powershell.exe").unwrap_or(ps) };
    out.push(Profile { kind: Kind::WindowsPowerShell, name: "Windows PowerShell".into(), short: "powershell".into(), exe: ps, distro: None });
    let cmd = sys.join("cmd.exe");
    let cmd = if p.exists(&cmd) { cmd } else { p.on_path("cmd.exe").unwrap_or(cmd) };
    out.push(Profile { kind: Kind::Cmd, name: "Command Prompt".into(), short: "cmd".into(), exe: cmd, distro: None });
    out
}

/// The profiles of the distributions `wsl.exe -l -q` listed (`wsl` is `wsl.exe` of the system folder).
#[must_use]
pub fn wsl_profiles(wsl: PathBuf, distros: &[String]) -> Vec<Profile> {
    distros.iter().map(|d| Profile { kind: Kind::Wsl, name: format!("{d} (WSL)"), short: d.clone(), exe: wsl.clone(), distro: Some(d.clone()) }).collect()
}

/// The names in the output of `wsl.exe -l -q`: UTF-16 with a byte order mark, one name a line. The two distributions of Docker Desktop
/// are not shells and are left out, so is a line that is a message (WSL not installed answers with a help text, in UTF-16 too: it
/// has spaces in its first line, a distribution's name has none).
#[must_use]
pub fn parse_wsl_list(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    let text = String::from_utf16_lossy(&units);
    let text = text.trim_start_matches('\u{feff}');
    let mut names: Vec<String> = Vec::new();
    for line in text.lines() {
        let name = line.trim().trim_matches('\0').trim();
        if name.is_empty() || name.contains(' ') || name.starts_with("docker-desktop") || names.iter().any(|n| n == name) {
            continue;
        }
        names.push(name.to_owned());
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    struct Made {
        path: Vec<&'static str>,
        app: Vec<&'static str>,
    }

    impl Probe for Made {
        fn on_path(&self, exe: &str) -> Option<PathBuf> {
            self.path.iter().find(|p| p.ends_with(exe)).map(PathBuf::from)
        }
        fn app_path(&self, exe: &str) -> Option<PathBuf> {
            self.app.iter().find(|p| p.ends_with(exe)).map(PathBuf::from)
        }
        fn system_dir(&self) -> PathBuf {
            PathBuf::from(r"C:\Windows\System32")
        }
        fn exists(&self, p: &Path) -> bool {
            let s = p.to_string_lossy();
            self.path.iter().chain(self.app.iter()).any(|x| *x == s) || s.starts_with(r"C:\Windows\System32")
        }
    }

    #[test]
    fn pwsh_comes_first_when_it_is_there() {
        let m = Made { path: vec![r"C:\Program Files\PowerShell\7\pwsh.exe"], app: vec![] };
        let names: Vec<String> = detect(&m).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["PowerShell 7", "Windows PowerShell", "Command Prompt"]);
    }

    #[test]
    fn pwsh_is_found_under_app_paths_when_the_path_lacks_it() {
        let m = Made { path: vec![], app: vec![r"C:\Program Files\PowerShell\7\pwsh.exe"] };
        let p = detect(&m);
        assert_eq!(p[0].kind, Kind::Pwsh);
        assert_eq!(p[0].exe, PathBuf::from(r"C:\Program Files\PowerShell\7\pwsh.exe"));
    }

    #[test]
    fn without_pwsh_windows_powershell_is_the_default() {
        let m = Made { path: vec![], app: vec![] };
        let p = detect(&m);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].kind, Kind::WindowsPowerShell);
        assert!(p[0].exe.ends_with("powershell.exe") && p[1].exe.ends_with("cmd.exe"));
    }

    #[test]
    fn a_pwsh_that_is_gone_from_the_disk_is_not_offered() {
        struct Gone;
        impl Probe for Gone {
            fn on_path(&self, _: &str) -> Option<PathBuf> {
                None
            }
            fn app_path(&self, _: &str) -> Option<PathBuf> {
                Some(PathBuf::from(r"D:\removed\pwsh.exe"))
            }
            fn system_dir(&self) -> PathBuf {
                PathBuf::from(r"C:\Windows\System32")
            }
            fn exists(&self, p: &Path) -> bool {
                p.starts_with(r"C:\Windows")
            }
        }
        assert!(detect(&Gone).iter().all(|p| p.kind != Kind::Pwsh));
    }

    fn utf16(s: &str, bom: bool) -> Vec<u8> {
        let mut u: Vec<u16> = if bom { vec![0xfeff] } else { vec![] };
        u.extend(s.encode_utf16());
        u.iter().flat_map(|c| c.to_le_bytes()).collect()
    }

    #[test]
    fn the_distributions_are_read_from_wsl_output() {
        let out = utf16("Ubuntu\r\ndocker-desktop\r\ndocker-desktop-data\r\nDebian\r\n", true);
        assert_eq!(parse_wsl_list(&out), ["Ubuntu", "Debian"]);
        let profiles = wsl_profiles(PathBuf::from("wsl.exe"), &parse_wsl_list(&out));
        assert_eq!(profiles[0].name, "Ubuntu (WSL)");
        assert_eq!(profiles[1].distro.as_deref(), Some("Debian"));
    }

    #[test]
    fn a_message_is_not_a_distribution() {
        let out = utf16("Windows Subsystem for Linux has no installed distributions.\r\nInstall one with wsl --install\r\n", false);
        assert!(parse_wsl_list(&out).is_empty());
        assert!(parse_wsl_list(&[]).is_empty());
        assert!(parse_wsl_list(&[0x41]).is_empty());
    }
}
