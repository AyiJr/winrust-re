//! The only [`Storage`] that changes disks: the storage API's own methods (`MSFT_Partition.GetSupportedSize`, `Resize`,
//! `DeleteObject`, `AddAccessPath`, `RemoveAccessPath`; `MSFT_Disk.CreatePartition`; `MSFT_Volume.Format`), `SetVolumeLabelW` for a
//! label, and for formatting a volume that exists, Windows' own Format dialog (`SHFormatDrive`), as the design asks. It is made only
//! by the worker thread of an operation the user confirmed; no test, render or benchmark makes one.
use windows_sys::Win32::Foundation::{GetLastError, HWND};
use windows_sys::Win32::Storage::FileSystem::SetVolumeLabelW;
use windows_sys::Win32::UI::Shell::{SHFMT_CANCEL, SHFMT_ERROR, SHFMT_ID_DEFAULT, SHFMT_NOFORMAT, SHFMT_OPT_NONE, SHFormatDrive};
use winrust_common::wide;

use crate::layout::{Key, Layout};
use crate::ops::{Fs, Storage};
use crate::reader::{self, Here};
use crate::system;
use crate::wmi::{Arg, Wmi, num, text};

pub struct Real {
    wmi: Wmi,
    /// The owner of Windows' Format dialog.
    hwnd: isize,
}

impl Real {
    pub fn connect(hwnd: isize) -> Result<Self, String> {
        Ok(Self { wmi: Wmi::connect()?, hwnd })
    }

    fn partition(&self, at: Key) -> Result<String, String> {
        self.wmi.path(&format!("SELECT * FROM MSFT_Partition WHERE DiskNumber = {} AND Offset = {}", at.disk, at.offset), "The partition")
    }

    fn on_partition(&self, at: Key, method: &str, args: &[(&str, Arg<'_>)]) -> Result<(), String> {
        let p = self.partition(at)?;
        self.wmi.call(&p, "MSFT_Partition", method, args).map(drop)
    }

    /// The volume at `letter`; a new partition's volume can take a moment to appear.
    fn volume(&self, letter: char) -> Result<String, String> {
        for _ in 0..20 {
            let vols = self.wmi.query("SELECT * FROM MSFT_Volume")?;
            if let Some(v) = vols.iter().find(|v| num(v, "DriveLetter") as u32 == letter as u32) {
                return Ok(text(v, "__PATH"));
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        Err(format!("The volume {letter}: did not appear"))
    }
}

fn root(letter: char) -> String {
    format!("{letter}:\\")
}

impl Storage for Real {
    fn layout(&mut self) -> Result<Layout, String> {
        reader::read(&self.wmi, &Here::now())
    }

    fn supported_size(&mut self, at: Key) -> Result<(u64, u64), String> {
        let p = self.partition(at)?;
        let out = self.wmi.call(&p, "MSFT_Partition", "GetSupportedSize", &[])?;
        Ok((num(&out, "SizeMin"), num(&out, "SizeMax")))
    }

    fn resize(&mut self, at: Key, size: u64) -> Result<(), String> {
        self.on_partition(at, "Resize", &[("Size", Arg::U64(size))])
    }

    fn delete(&mut self, at: Key) -> Result<(), String> {
        self.on_partition(at, "DeleteObject", &[])
    }

    fn create(&mut self, disk: u32, offset: u64, size: u64, letter: char) -> Result<(), String> {
        let d = self.wmi.path(&format!("SELECT * FROM MSFT_Disk WHERE Number = {disk}"), "The disk")?;
        self.wmi.call(&d, "MSFT_Disk", "CreatePartition", &[("Size", Arg::U64(size)), ("Offset", Arg::U64(offset)), ("DriveLetter", Arg::Char(letter))]).map(drop)
    }

    fn format_new(&mut self, letter: char, fs: Fs, label: &str) -> Result<(), String> {
        let v = self.volume(letter)?;
        self.wmi.call(&v, "MSFT_Volume", "Format", &[("FileSystem", Arg::Text(fs.name())), ("FileSystemLabel", Arg::Text(label)), ("Full", Arg::Bool(false))]).map(drop)
    }

    fn format_dialog(&mut self, letter: char) -> Result<bool, String> {
        let drive = u32::from(letter as u8 - b'A');
        // SAFETY: a modal dialog of Windows owned by our window; it returns when the user closes it.
        let r = unsafe { SHFormatDrive(self.hwnd as HWND, drive, SHFMT_ID_DEFAULT, SHFMT_OPT_NONE as u32) };
        match r {
            SHFMT_CANCEL | SHFMT_NOFORMAT => Ok(false),
            SHFMT_ERROR => Err(t!("Windows не смогла отформатировать диск", "Windows could not format the drive", ja: "Windows はドライブをフォーマットできませんでした", pt: "O Windows não conseguiu formatar a unidade", zh: "Windows 无法格式化该驱动器").to_owned()),
            _ => Ok(true),
        }
    }

    fn remove_letter(&mut self, at: Key, letter: char) -> Result<(), String> {
        self.on_partition(at, "RemoveAccessPath", &[("AccessPath", Arg::Text(&root(letter)))])
    }

    fn add_letter(&mut self, at: Key, letter: char) -> Result<(), String> {
        self.on_partition(at, "AddAccessPath", &[("AccessPath", Arg::Text(&root(letter)))])
    }

    fn set_label(&mut self, letter: char, label: &str) -> Result<(), String> {
        // SAFETY: NUL-terminated strings that live for the call.
        if unsafe { SetVolumeLabelW(wide(&root(letter)).as_ptr(), wide(label).as_ptr()) } == 0 {
            // SAFETY: no arguments.
            return Err(system::message(unsafe { GetLastError() }));
        }
        Ok(())
    }
}
