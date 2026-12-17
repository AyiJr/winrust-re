//! Calendar editor drawn by the existing settings panel. The broker is a limited-user task.
use super::*;
use std::{io::{BufRead, BufReader, Read, Write}, os::windows::fs::OpenOptionsExt, path::PathBuf, sync::{Arc, Mutex}, time::{Duration, Instant}};

#[derive(Default)]
struct State { busy: bool, message: String, auto: Option<bool>, completed: bool }
pub(super) struct Editor {
    mode: u8,
    pub(super) focus: u8,
    name: String,
    url: String,
    state: Arc<Mutex<State>>,
}
impl Editor {
    pub(super) fn new(_calendar: bool) -> Self { Self { mode: 0, focus: 0, name: String::new(), url: String::new(), state: Arc::new(Mutex::new(State::default())) } }
    pub(super) fn editing(&self) -> bool { self.mode != 0 }
    pub(super) fn reset(&mut self) { self.mode=0; self.focus=0; self.name.clear(); self.url.clear(); }
    pub(super) fn start(&mut self, remove: bool) {
        if let Ok(mut st)=self.state.lock() { if st.busy {return;} st.completed=false; st.message.clear(); }
        self.reset(); self.mode=if remove {2} else {1};
    }
    pub(super) fn poll(&mut self) {
        let done=self.state.lock().map(|mut st| { let done=st.completed; st.completed=false; done }).unwrap_or(false);
        if done && self.editing() {self.reset();}
    }
    pub(super) fn tab(&mut self) { if self.mode==1 { self.focus=1-self.focus; } }
    fn field(&mut self) -> (&mut String, usize) { if self.focus==1 && self.mode==1 { (&mut self.url, 4096) } else { (&mut self.name, 40) } }
    pub(super) fn text(&mut self, ch: char) { if !self.editing() {return;} let (s,n)=self.field(); match ch { '\u{1}' => s.clear(), '\u{8}' => {s.pop();}, c if c.is_ascii_graphic() && s.len()<n => s.push(c), _=>{} } }
    pub(super) fn paste(&mut self) { if let Some(t)=winrust_ui::window::clipboard_text(0) { let (s,n)=self.field(); if t.trim().len()<=n && t.trim().bytes().all(|b| b.is_ascii_graphic()) { *s=t.trim().to_owned(); } } }
    pub(super) fn auto(&self) -> Option<bool> { self.state.lock().ok().and_then(|s| s.auto) }
    pub(super) fn status(&mut self) { self.send("status"); }
    pub(super) fn send(&mut self, op: &str) { self.request(format!("{op}\n")); }
    pub(super) fn save(&mut self) {
        if !self.editing() {return;}
        if self.name.is_empty() || !self.name.bytes().all(|c| c.is_ascii_alphanumeric() || c==b'_' || c==b'-') || (self.mode==1 && !(self.url.starts_with("https://") || self.url.starts_with("webcal://"))) {
            if let Ok(mut st)=self.state.lock() {st.message="Enter a valid name and HTTPS URL".into();} return;
        }
        let req=if self.mode==1 {format!("add\n{}\n{}\n",self.name,self.url)} else {format!("remove\n{}\n",self.name)};
        self.request(req);
    }
    fn request(&self, req: String) -> bool {
        let Ok(mut st)=self.state.lock() else {return false;}; if st.busy {return false;} st.busy=true; st.completed=false; st.message="Working…".into(); drop(st);
        let state=self.state.clone();
        std::thread::spawn(move || { let result=exchange(&req); if let Ok(mut st)=state.lock() {st.busy=false; match result {Ok((msg,auto,ok))=>{st.message=msg;st.auto=auto;st.completed=ok;},Err(msg)=>{st.message=msg.into();}}} });
        true
    }
}
fn exchange(req: &str) -> Result<(String,Option<bool>,bool), &'static str> {
    // No plaintext URL on disk or the command line. A random per-install pipe name is read from the user's profile.
    let dir=PathBuf::from(std::env::var_os("APPDATA").ok_or("Account store unavailable")?).join("WinRust");
    let mut key=String::new();
    std::fs::File::open(dir.join("calendar-broker-id.txt")).map_err(|_|"Install the calendar backend first")?.take(128).read_to_string(&mut key).map_err(|_|"Invalid backend ID")?;
    let key=key.trim(); if key.len()!=32 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {return Err("Invalid calendar backend ID");}
    let root=PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows directory unavailable")?);
    use std::os::windows::process::CommandExt;
    let result=std::process::Command::new(root.join(r"System32\schtasks.exe")).args(["/Run","/TN","WinRust-CalendarBroker"]).creation_flags(0x08000000).output().map_err(|_|"Cannot start calendar backend")?;
    if !result.status.success() {return Err("Calendar backend task could not start");}
    let path=format!(r"\\.\pipe\WinRustCalendar-{key}");
    let start=Instant::now();
    let mut pipe=loop {
        // SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION: do not allow a pipe server to impersonate this elevated client.
        match std::fs::OpenOptions::new().read(true).write(true).security_qos_flags(0x00010000).open(&path) {
            Ok(p)=>break p, Err(_) if start.elapsed()<Duration::from_secs(8)=>std::thread::sleep(Duration::from_millis(100)), Err(_)=>return Err("Calendar backend did not respond"),
        }
    };
    pipe.write_all(req.as_bytes()).map_err(|_|"Calendar request failed")?;
    let mut response=String::new(); BufReader::new(pipe.take(2048)).read_line(&mut response).map_err(|_|"Calendar response failed")?;
    let mut parts=response.trim().splitn(3,'\t'); let auto=match parts.next(){Some("on")=>Some(true),Some("off")=>Some(false),_=>None};
    let ok=match parts.next(){Some("ok")=>true,Some("error")=>false,_=>return Err("Calendar backend returned invalid status")};
    let msg=parts.next().ok_or("Calendar backend returned no status")?;
    Ok((msg.chars().filter(|c| !c.is_control()).take(100).collect(),auto,ok))
}
impl SettingsPanel {
    pub(super) fn calendar_page(&self,b:&mut B,m:Measure<'_>)->f32 {
        if !self.calendar.editing() {
            let mut y=self.cat_page(b,m)-PAD;
            let (msg,auto)=self.calendar.state.lock().map(|s|(s.message.clone(),s.auto)).unwrap_or_default();
            let label=match auto {Some(true)=>"Automatic sync: On",Some(false)=>"Automatic sync: Off",None=>"Automatic sync: Unknown"};
            b.text(Rect::new(20.0,y+4.0,CW-24.0,18.0),label,SMALL,Tone::Soft); y+=24.0;
            if !msg.is_empty(){ for line in wrap(m,&msg,SMALL,CW-24.0) { b.text(Rect::new(20.0,y,CW-24.0,18.0),line,SMALL,Tone::Dim);y+=19.0; } }
            if auto.is_some() { y=Self::row(b,CAL_STATUS,y,Row::new(REFRESH,"Refresh status")); } return y+PAD;
        }
        let removing=self.calendar.mode==2;
        let mut y=self.head(b,m,if removing {"Remove calendar"} else {"Add iCal subscription"},if removing {"Enter the exact saved account name"} else {"Private HTTPS calendar feed"});
        let fields=if removing {1} else {2};
        for i in 0..fields {
            let (label,value,id)=if i==0 {("Calendar name",self.calendar.name.clone(),CAL_NAME)} else {("Private iCal URL","•".repeat(self.calendar.url.len().min(35)),CAL_URL)};
            b.text(Rect::new(20.0,y,CW-24.0,18.0),label,SMALL,Tone::Soft); y+=22.0;
            let r=Rect::new(16.0,y,W-32.0,42.0);
            b.put(id,r,K::Field { value, focus:self.calendar.focus==i }); y+=54.0;
        }
        b.text(Rect::new(20.0,y,CW-24.0,18.0),if removing {"The final saved account cannot be removed."} else {"Paste with Ctrl+V. URL is masked and saved with DPAPI."},SMALL,Tone::Dim); y+=25.0;
        b.put(CAL_SAVE,Rect::new(16.0,y,W-32.0,40.0),K::Button{label:if removing {"Remove calendar".into()} else {"Connect calendar".into()},red:removing}); y+=48.0;
        if let Ok(st)=self.calendar.state.lock() { if !st.message.is_empty(){ for line in wrap(m,&st.message,SMALL,CW-24.0) { b.text(Rect::new(20.0,y,CW-24.0,18.0),line,SMALL,Tone::Dim);y+=19.0; } } }
        y+PAD
    }
}
