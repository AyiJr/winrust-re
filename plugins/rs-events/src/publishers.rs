//! The text of an event: its publisher's message with the event's data put in. Slow (a publisher's message file is loaded the first
//! time), so only what is on screen, selected or searched is asked for, and the publishers stay open between questions. One
//! [`Publishers`] serves one worker at a time.
use std::collections::HashMap;
use std::path::PathBuf;

use windows_sys::Win32::System::EventLog::*;
use winrust_common::from_wide;

use crate::evt::{self, Handle};
use crate::xml;

/// A buffer came back with the text though some of its inserts could not be filled in (the `%1` stays): still the text.
const NEARLY: [u32; 3] = [15029, 15030, 15031];
/// Publishers kept open; past this the cache starts again (a log rarely has more than some dozens).
const KEPT: usize = 96;

#[derive(Default)]
pub struct Publishers {
    open: HashMap<String, Option<Handle>>,
    /// The file the events are from: it may carry its publishers' texts with it.
    file: Option<PathBuf>,
    buf: Vec<u16>,
}

impl Publishers {
    /// The events asked about next are from this file (none: from this PC).
    pub fn set_file(&mut self, file: Option<PathBuf>) {
        if self.file != file {
            self.file = file;
            self.open.clear();
        }
    }

    fn format(&mut self, ev: &Handle, provider: &str, what: u32) -> Option<String> {
        if self.open.len() >= KEPT && !self.open.contains_key(provider) {
            self.open.clear();
        }
        let file = self.file.as_deref();
        let meta = self.open.entry(provider.to_owned()).or_insert_with(|| evt::publisher(provider, file).or_else(|e| if file.is_some() { evt::publisher(provider, None) } else { Err(e) }).ok());
        let meta = meta.as_ref().map_or(0, Handle::raw);
        if self.buf.is_empty() {
            self.buf.resize(1024, 0);
        }
        self.buf[0] = 0;
        // SAFETY: live handles (0 lets a forwarded event use the text it brought with it); the buffer is as long as is said.
        let r = evt::grow(&mut self.buf, 2, |p, n, used| unsafe { EvtFormatMessage(meta, ev.raw(), 0, 0, std::ptr::null(), what, n, p, used) });
        if r.is_err_and(|e| !NEARLY.contains(&e)) {
            return None;
        }
        Some(from_wide(&self.buf).trim_end().replace("\r\n", "\n")).filter(|s| !s.is_empty())
    }

    pub fn message(&mut self, ev: &Handle, provider: &str) -> Option<String> {
        self.format(ev, provider, EvtFormatMessageEvent)
    }

    pub fn task(&mut self, ev: &Handle, provider: &str) -> Option<String> {
        self.format(ev, provider, EvtFormatMessageTask)
    }

    /// The text for the table and the search: the message, or what an event without one carries.
    pub fn text(&mut self, ev: &Handle, provider: &str, id: u16) -> String {
        self.message(ev, provider).unwrap_or_else(|| {
            let data = evt::xml(ev).map(|x| xml::data(&x)).unwrap_or_default();
            if data.is_empty() { no_message(id, provider) } else { data.join(", ") }
        })
    }
}

/// What stands for the message of an event whose publisher is not installed (or has no text for it).
pub fn no_message(id: u16, provider: &str) -> String {
    tf!("Не найдено описание события {} из источника «{}». Программа, которая его записала, удалена или не поставляет текст.", "The description for event {} from source {} cannot be found. The program that wrote it is not installed or has no text for it.", ja: "ソース「{1}」のイベント {0} の説明が見つかりません。書き込んだプログラムがインストールされていないか、説明文がありません。", pt: "A descrição do evento {} da fonte {} não foi encontrada. O programa que o gravou não está instalado ou não tem texto para ele.", zh: "找不到来源“{1}”的事件 {0} 的说明。写入它的程序未安装或没有提供说明文本。", id, provider)
}

/// The same in the details, with the data the event carries, as Windows shows it.
pub fn no_message_with(id: u16, provider: &str, data: &[String]) -> String {
    let mut s = no_message(id, provider);
    if !data.is_empty() {
        s.push_str("\n\n");
        s.push_str(t!("Сведения, записанные с событием:", "The event carries this information:", ja: "イベントに含まれる情報:", pt: "O evento traz estas informações:", zh: "事件包含以下信息："));
        for d in data {
            s.push('\n');
            s.push_str(d);
        }
    }
    s
}
