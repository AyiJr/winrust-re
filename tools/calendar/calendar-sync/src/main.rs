use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use std::{io::{self, Read, Write}, path::PathBuf};
type Res<T> = Result<T, &'static str>;
const MAX: u64 = 10 * 1024 * 1024;
#[derive(Clone, Debug)]
struct Prop { name: String, params: String, value: String }
fn events(text: &str) -> Res<Vec<Vec<Prop>>> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        if line.starts_with(' ') || line.starts_with('\t') {
            lines.last_mut().ok_or("Invalid folded line")?.push_str(&line[1..]);
        } else { lines.push(line.to_owned()); }
    }
    let mut stack = Vec::new(); let mut result = Vec::new(); let mut event = Vec::new();
    let mut calendar = false;
    for line in lines {
        if line.is_empty() { continue; }
        let (key, val) = line.split_once(':').ok_or("Invalid content line")?;
        if key.eq_ignore_ascii_case("BEGIN") {
            let name = val.to_ascii_uppercase();
            if stack.is_empty() && name == "VCALENDAR" { calendar = true; }
            if name == "VEVENT" { event.clear(); }
            stack.push(name); continue;
        }
        if key.eq_ignore_ascii_case("END") {
            if stack.pop().as_deref() != Some(val.to_ascii_uppercase().as_str()) { return Err("Unbalanced calendar"); }
            if val.eq_ignore_ascii_case("VEVENT") { result.push(std::mem::take(&mut event)); }
            continue;
        }
        if stack.last().map(String::as_str) == Some("VEVENT") {
            let (name, params) = key.split_once(';').unwrap_or((key, ""));
            event.push(Prop { name: name.to_ascii_uppercase(), params: params.to_owned(), value: val.to_owned() });
        }
    }
    if !calendar || !stack.is_empty() { return Err("Invalid VCALENDAR"); }
    Ok(result)
}
fn prop<'a>(e: &'a [Prop], name: &str) -> Option<&'a Prop> { e.iter().find(|p| p.name == name) }
fn stamp(p: &Prop, zone: Tz) -> Res<(DateTime<Tz>, bool)> {
    let v = p.value.as_str();
    if v.len() == 8 {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").map_err(|_| "Invalid DATE")?;
        return Ok((zone.from_local_datetime(&d.and_hms_opt(0,0,0).unwrap()).earliest().ok_or("Invalid local date")?, true));
    }
    let utc = v.ends_with('Z');
    let dt = NaiveDateTime::parse_from_str(v.trim_end_matches('Z'), "%Y%m%dT%H%M%S").map_err(|_| "Invalid date-time")?;
    let tz = if utc { chrono_tz::UTC } else if let Some(z) = p.params.split(';').find_map(|s| { let (k,v)=s.split_once('=')?; k.eq_ignore_ascii_case("TZID").then_some(v.trim_matches('"')) }) { z.parse().map_err(|_| "Unsupported TZID")? } else { zone };
    Ok((tz.from_local_datetime(&dt).earliest().ok_or("Nonexistent local time")?, false))
}
fn title(s: &str) -> String {
    let mut t = String::new(); let mut it = s.chars();
    while let Some(c)=it.next() { if c=='\\' { match it.next() { Some('n'|'N')=>t.push(' '), Some(x)=>t.push(x), None=>{} } } else { t.push(c); } }
    let t: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(180).collect();
    if t.is_empty() { "Untitled event".into() } else { t }
}
fn normalize(text: &str, zone: Tz, today: NaiveDate) -> Res<Vec<(NaiveDate,String,String)>> {
    let all = events(text)?; let first = today-Duration::days(30); let last=today+Duration::days(180);
    let mut rows=Vec::new();
    // Fail closed on unsupported recurrence overrides rather than silently losing appointments.
    if all.iter().any(|e| prop(e,"RECURRENCE-ID").is_some() || prop(e,"EXRULE").is_some()) { return Err("Feed contains recurrence overrides or EXRULE; keep existing cache and use Python importer for now"); }
    for e in all {
        if prop(&e,"STATUS").is_some_and(|p|p.value.eq_ignore_ascii_case("CANCELLED")) {continue;}
        let p=prop(&e,"DTSTART").ok_or("Missing DTSTART")?;
        let (start,day)=stamp(p,zone)?;
        if prop(&e,"DURATION").is_some() && prop(&e,"DTEND").is_none() { return Err("DURATION not supported yet"); }
        let end=prop(&e,"DTEND").map(|p|stamp(p,zone)).transpose()?.map(|x|x.0).unwrap_or_else(|| if day {start+Duration::days(1)}else{start});
        if end<start {return Err("Invalid event duration");}
        let duration=end-start;
        let day_count=(end.date_naive()-start.date_naive()).num_days().max(1);
        let summary=title(prop(&e,"SUMMARY").map(|p|p.value.as_str()).unwrap_or("Untitled event"));
        let mut starts=vec![start];
        if let Some(rule)=prop(&e,"RRULE") {
            let ds=if day {format!("DTSTART:{}T000000Z",start.format("%Y%m%d"))} else {format!("DTSTART;TZID={}:{}",start.timezone(),start.format("%Y%m%dT%H%M%S"))};
            let set: rrule::RRuleSet=format!("{}\nRRULE:{}",ds,rule.value).parse().map_err(|_|"Unsupported RRULE")?;
            let result=set.all(20000);
            // For infinite series, a cap is expected; require that the window was reached.
            if result.limited && result.dates.last().is_none_or(|d| d.date_naive()<=last) {return Err("Recurrence expansion limit");}
            for d in result.dates { if day { starts.push(zone.from_local_datetime(&d.date_naive().and_hms_opt(0,0,0).unwrap()).earliest().ok_or("Invalid date")?); } else { starts.push(d.with_timezone(&start.timezone())); } }
        }
        let mut excluded=Vec::new();
        for p in e.iter().filter(|p|p.name=="RDATE" || p.name=="EXDATE") {
            for v in p.value.split(',') { let mut q=p.clone(); q.value=v.to_owned(); let (d,_)=stamp(&q,zone)?; if p.name=="RDATE" {starts.push(d)}else{excluded.push(d)} }
        }
        starts.sort(); starts.dedup();
        for d in starts.into_iter().filter(|d|!excluded.contains(d)) {
            let local=d.with_timezone(&zone);
            let begin=if day {d.date_naive()}else{local.date_naive()};
            let finish=if day {begin+Duration::days(day_count-1)}else{((local+duration-Duration::nanoseconds(1)).date_naive()).max(begin)};
            let mut date=begin.max(first);
            while date<=finish.min(last) {
                let time=if day {"All day".into()}else if date==begin {local.format("%H:%M").to_string()}else{"Continued".into()};
                rows.push((date,time,summary.clone())); if rows.len()>10000 {return Err("Too many rows");} date+=Duration::days(1);
            }
        }
    }
    rows.sort(); Ok(rows)
}
fn prompt(s:&str)->Res<String>{print!("{s}");io::stdout().flush().map_err(|_|"Console error")?;let mut v=String::new();io::stdin().read_line(&mut v).map_err(|_|"Console error")?;Ok(v.trim().to_owned())}
fn run()->Res<()> {
    let zone:Tz=prompt("Calendar timezone [Asia/Jakarta]: ")?.trim().to_owned().pipe(|s|if s.is_empty(){"Asia/Jakarta".to_owned()}else{s}).parse().map_err(|_|"Invalid timezone")?;
    let mode=prompt("Source [1=ICS file, 2=private HTTPS URL]: ")?;
    let mut reader:Box<dyn Read>=match mode.as_str(){
        "1"=>Box::new(std::fs::File::open(prompt("ICS path: ")?.trim_matches('"')).map_err(|_|"Cannot open file")?),
        "2"=>{let secret=rpassword::prompt_password("Private iCal URL (hidden): ").map_err(|_|"Console error")?;let s=secret.trim();let s=if let Some(rest)=s.strip_prefix("webcal://"){format!("https://{rest}")}else{s.to_owned()};let url=reqwest::Url::parse(&s).map_err(|_|"Invalid URL")?;if url.scheme()!="https" {return Err("HTTPS required");}let client=reqwest::blocking::Client::builder().https_only(true).redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(30)).build().map_err(|_|"HTTP initialization failed")?;let res=client.get(url).send().map_err(|_|"Feed download failed")?;if !res.status().is_success(){return Err("Feed returned non-success HTTP status (redirects disabled)");}Box::new(res)},
        _=>return Err("Invalid source")};
    let mut bytes=Vec::new();reader.by_ref().take(MAX+1).read_to_end(&mut bytes).map_err(|_|"Read failed")?;if bytes.len() as u64>MAX{return Err("Feed too large");}
    let rows=normalize(std::str::from_utf8(&bytes).map_err(|_|"Feed not UTF-8")?,zone,Utc::now().with_timezone(&zone).date_naive())?;
    let payload:String=rows.iter().map(|(d,t,s)|format!("{d}\t{t}\t{s}\n")).collect();if payload.len()>1048576{return Err("Cache too large");}
    let dir=PathBuf::from(std::env::var_os("APPDATA").ok_or("APPDATA missing")?).join("WinRust");std::fs::create_dir_all(&dir).map_err(|_|"Cannot create cache folder")?;let dest=dir.join("calendar-events.tsv");
    println!("Prepared {} rows.",rows.len());if dest.exists()&& !prompt("Replace existing agenda cache? [y/N]: ")?.eq_ignore_ascii_case("y"){println!("Cancelled.");return Ok(());}
    let mut temp=tempfile::NamedTempFile::new_in(&dir).map_err(|_|"Cannot create temporary cache")?;temp.write_all(payload.as_bytes()).map_err(|_|"Cache write failed")?;temp.as_file().sync_all().map_err(|_|"Cache flush failed")?;temp.persist(&dest).map_err(|_|"Cache replacement failed")?;println!("Imported {} rows.",rows.len());Ok(())
}
fn sync_saved()->Res<()> {
    let zone: Tz = "Asia/Jakarta".parse().map_err(|_| "Invalid timezone")?;
    let today = Utc::now().with_timezone(&zone).date_naive();
    let mut input=String::new();
    io::stdin().take(131073).read_to_string(&mut input).map_err(|_|"Input failed")?;
    if input.len()>131072 { return Err("Account input too large"); }
    let urls:Vec<_>=input.lines().map(str::trim).filter(|s|!s.is_empty()).collect();
    if urls.is_empty() || urls.len()>32 {return Err("Expected 1 to 32 accounts");}
    let client=reqwest::blocking::Client::builder().https_only(true).redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(30)).build().map_err(|_|"HTTP initialization failed")?;
    let mut rows=Vec::new();
    for (i,secret) in urls.iter().enumerate() {
        let s=if let Some(rest)=secret.strip_prefix("webcal://"){format!("https://{rest}")}else{secret.to_string()};
        let url=reqwest::Url::parse(&s).map_err(|_|"Invalid URL")?;
        if url.scheme()!="https" || !url.username().is_empty() || url.password().is_some(){return Err("HTTPS URL without userinfo required");}
        let mut res=client.get(url).send().map_err(|_|"Feed download failed")?;
        if !res.status().is_success(){return Err("Feed returned non-success HTTP status");}
        let mut bytes=Vec::new();res.by_ref().take(MAX+1).read_to_end(&mut bytes).map_err(|_|"Read failed")?;
        if bytes.len() as u64>MAX{return Err("Feed too large");}
        let parsed=normalize(std::str::from_utf8(&bytes).map_err(|_|"Feed not UTF-8")?,zone,today)?;
        println!("Account {}: {} rows",i+1,parsed.len());
        rows.extend(parsed);
        if rows.len()>10000{return Err("Too many combined rows");}
    }
    rows.sort();
    let payload:String=rows.iter().map(|(d,t,s)|format!("{d}\t{t}\t{s}\n")).collect();
    if payload.len()>1048576{return Err("Cache too large");}
    let dir=PathBuf::from(std::env::var_os("APPDATA").ok_or("APPDATA missing")?).join("WinRust");
    std::fs::create_dir_all(&dir).map_err(|_|"Cannot create cache folder")?;
    let mut temp=tempfile::NamedTempFile::new_in(&dir).map_err(|_|"Cannot create temporary cache")?;
    temp.write_all(payload.as_bytes()).map_err(|_|"Cache write failed")?;
    temp.as_file().sync_all().map_err(|_|"Cache flush failed")?;
    temp.persist(dir.join("calendar-events.tsv")).map_err(|_|"Cache replacement failed")?;
    println!("Imported {} rows from {} accounts.",rows.len(),urls.len());Ok(())
}
trait Pipe:Sized{fn pipe<T>(self,f:impl FnOnce(Self)->T)->T{f(self)}}impl<T> Pipe for T{}
fn main(){if let Err(e)=if std::env::args().nth(1).as_deref()==Some("--sync-stdin"){sync_saved()}else{run()}{eprintln!("Import failed: {e}");std::process::exit(1)}}
#[cfg(test)] mod tests {use super::*;#[test]fn simple(){let text="BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20261216T063000Z\nSUMMARY:Test\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART;VALUE=DATE:20261216\nSUMMARY:Birthday\nEND:VEVENT\nEND:VCALENDAR";let rows=normalize(text,chrono_tz::Asia::Jakarta,NaiveDate::from_ymd_opt(2026,12,15).unwrap()).unwrap();assert_eq!(rows.len(),2);assert_eq!(rows[0].1,"13:30");assert_eq!(rows[1].1,"All day");}}
