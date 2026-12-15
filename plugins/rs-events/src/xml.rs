//! An event's XML as a person reads it (a line for each element, two spaces for each level), the data inside it, and an event as text
//! for the clipboard.

enum Tok<'a> {
    Open(&'a str),
    Close(&'a str),
    /// `<a/>`, and whatever else stands in angle brackets without a body.
    Whole(&'a str),
    Text(&'a str),
}

/// The end of the tag that starts at 0: the `>` outside quotes.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in s.bytes().enumerate() {
        match (quote, b) {
            (Some(q), b) if b == q => quote = None,
            (Some(_), _) => {}
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'>') => return Some(i + 1),
            _ => {}
        }
    }
    None
}

fn tokens(mut s: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    while !s.is_empty() {
        if s.starts_with('<') {
            let Some(end) = tag_end(s) else {
                out.push(Tok::Text(s));
                break;
            };
            let tag = &s[..end];
            out.push(if tag.starts_with("</") { Tok::Close(tag) } else if tag.ends_with("/>") || tag.starts_with("<?") || tag.starts_with("<!") { Tok::Whole(tag) } else { Tok::Open(tag) });
            s = &s[end..];
        } else {
            let end = s.find('<').unwrap_or(s.len());
            if !s[..end].trim().is_empty() {
                out.push(Tok::Text(&s[..end]));
            }
            s = &s[end..];
        }
    }
    out
}

/// The XML with a line for each element; an element that holds only text stays on one line, its text as it was.
pub fn pretty(xml: &str) -> String {
    let toks = tokens(xml);
    let mut out = String::with_capacity(xml.len() * 5 / 4);
    let mut depth = 0usize;
    let mut i = 0;
    while i < toks.len() {
        if i > 0 {
            out.push('\n');
        }
        if matches!(toks[i], Tok::Close(_)) {
            depth = depth.saturating_sub(1);
        }
        out.extend(std::iter::repeat_n("  ", depth));
        match toks[i] {
            Tok::Open(t) => {
                out.push_str(t);
                match (toks.get(i + 1), toks.get(i + 2)) {
                    (Some(Tok::Close(c)), _) => {
                        out.push_str(c);
                        i += 1;
                    }
                    (Some(Tok::Text(x)), Some(Tok::Close(c))) => {
                        out.push_str(x);
                        out.push_str(c);
                        i += 2;
                    }
                    _ => depth += 1,
                }
            }
            Tok::Close(t) | Tok::Whole(t) | Tok::Text(t) => out.push_str(t),
        }
        i += 1;
    }
    out
}

/// `&lt;` and the like as the characters they stand for; what is not one stays.
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.find(';').filter(|&e| e <= 10);
        let ch = end.and_then(|e| match &rest[1..e] {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n => n.strip_prefix("#x").map(|h| u32::from_str_radix(h, 16)).or_else(|| n.strip_prefix('#').map(str::parse)).and_then(Result::ok).and_then(char::from_u32),
        });
        match (ch, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out + rest
}

/// The values an event carries (all texts after its `System` part), in order.
pub fn data(xml: &str) -> Vec<String> {
    let body = xml.find("</System>").map_or(xml, |i| &xml[i..]);
    let body = body.find("<RenderingInfo").map_or(body, |i| &body[..i]);
    tokens(body).iter().filter_map(|t| if let Tok::Text(s) = t { Some(unescape(s).trim().to_owned()) } else { None }).collect()
}

/// What an event says of itself for the clipboard.
pub struct Copy<'a> {
    pub log: &'a str,
    pub src: &'a str,
    pub when: &'a str,
    pub id: u16,
    pub task: &'a str,
    pub level: &'a str,
    pub user: &'a str,
    pub computer: &'a str,
    pub text: &'a str,
}

/// Lines end as Windows' programs want them, and nothing is in it that would end the clipboard's text early (a NUL) or is no
/// character at all; tabs stay.
pub fn for_clipboard(s: &str) -> String {
    let s: String = s.chars().filter(|&c| c == '\n' || c == '\t' || !c.is_control()).collect();
    s.replace('\n', "\r\n")
}

pub fn as_text(c: &Copy<'_>) -> String {
    let id = c.id.to_string();
    let rows = [
        (t!("Журнал", "Log", ja: "ログ", pt: "Log", zh: "日志"), c.log),
        (t!("Источник", "Source", ja: "ソース", pt: "Fonte", zh: "来源"), c.src),
        (t!("Время", "Time", ja: "日時", pt: "Data e hora", zh: "时间"), c.when),
        (t!("Код события", "Event ID", ja: "イベント ID", pt: "ID do evento", zh: "事件 ID"), &id),
        (t!("Уровень", "Level", ja: "レベル", pt: "Nível", zh: "级别"), c.level),
        (t!("Задача", "Task", ja: "タスク", pt: "Tarefa", zh: "任务"), c.task),
        (t!("Пользователь", "User", ja: "ユーザー", pt: "Usuário", zh: "用户"), c.user),
        (t!("Компьютер", "Computer", ja: "コンピューター", pt: "Computador", zh: "计算机"), c.computer),
    ];
    let mut s: String = rows.iter().map(|(k, v)| format!("{k}: {v}\n")).collect();
    s.push('\n');
    s.push_str(c.text);
    s.push('\n');
    for_clipboard(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "<Event xmlns='http://x/event'><System><Provider Name='a > b'/><EventID Qualifiers='16384'>7036</EventID><Correlation/></System><EventData><Data Name='p1'>Поиск &lt;Windows&gt; &amp; co</Data><Data Name='p2'></Data><Data>  two\nlines </Data></EventData></Event>";

    #[test]
    fn each_element_has_its_line_and_texts_stay_as_they_were() {
        let want = "<Event xmlns='http://x/event'>\n  <System>\n    <Provider Name='a > b'/>\n    <EventID Qualifiers='16384'>7036</EventID>\n    <Correlation/>\n  </System>\n  <EventData>\n    <Data Name='p1'>Поиск &lt;Windows&gt; &amp; co</Data>\n    <Data Name='p2'></Data>\n    <Data>  two\nlines </Data>\n  </EventData>\n</Event>";
        assert_eq!(pretty(ONE), want);
    }

    #[test]
    fn broken_xml_is_shown_and_does_not_hang() {
        for s in ["", "<", "<a", "</a></b>", "a<b>c", "<a 'x>", "<a><b></a>"] {
            let p = pretty(s);
            assert_eq!(p.replace(['\n', ' '], ""), s.replace(' ', ""), "{s:?}");
        }
    }

    #[test]
    fn the_data_of_an_event_is_its_texts_unescaped() {
        assert_eq!(data(ONE), ["Поиск <Windows> & co", "two\nlines"]);
        assert_eq!(data("<Event><System><EventID>1</EventID></System><UserData><X><Y>7</Y></X></UserData><RenderingInfo><Message>m</Message></RenderingInfo></Event>"), ["7"]);
        assert_eq!(unescape("&#65;&#x42; &nope; & &amp;lt; &#xD800;"), "AB &nope; & &lt; &#xD800;");
    }

    #[test]
    fn the_copied_text_survives_the_clipboard() {
        let c = Copy { log: "Система", src: "disk", when: "2026-12-15 15:48:09", id: 153, task: "Нет", level: "Предупреждение", user: "", computer: "PC", text: "a\u{0}b\u{7}\tc\nновая 日本語 😀" };
        let s = as_text(&c);
        assert!(s.starts_with("Журнал: Система\r\nИсточник: disk\r\n"));
        assert!(s.ends_with("Компьютер: PC\r\n\r\nab\tc\r\nновая 日本語 😀\r\n"), "{s:?}");
        assert!(!s.contains('\0') && !s.replace("\r\n", "").contains(['\r', '\n']));
    }
}
