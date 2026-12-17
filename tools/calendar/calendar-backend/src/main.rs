#![cfg_attr(not(test), windows_subsystem = "windows")]
mod dpapi;
mod pipe;
use std::{fs::{self,File}, io::{Read,Write,BufReader}, path::{Path,PathBuf}, process::{Command,Stdio}, os::windows::process::CommandExt};
use windows::{core::{BSTR,GUID}, Win32::{Foundation::VARIANT_BOOL,System::{Com::{CoInitializeEx,CoUninitialize,CoCreateInstance,COINIT_MULTITHREADED,CLSCTX_INPROC_SERVER},TaskScheduler::{ITaskService,IRegisteredTask},Variant::VARIANT}}};
type Res<T> = Result<T,&'static str>;
fn engine()->Res<PathBuf>{Ok(std::env::current_exe().map_err(|_|"Backend path unavailable")?.with_file_name("calendar-sync.exe"))}
const SYNC:&str="WinRust-CalendarSync";
fn root()->Res<PathBuf>{Ok(PathBuf::from(std::env::var_os("APPDATA").ok_or("APPDATA missing")?).join("WinRust"))}
fn name_ok(s:&str)->bool{!s.is_empty()&&s.len()<=40&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')}
fn valid_url(s:&str)->Res<String>{
    if s.is_empty()||s.len()>4096||!s.bytes().all(|b|b.is_ascii_graphic()){return Err("Invalid HTTPS calendar URL.");}
    let s=if let Some(x)=s.strip_prefix("webcal://"){format!("https://{x}")}else{s.to_owned()};
    let u=url::Url::parse(&s).map_err(|_|"Invalid HTTPS calendar URL.")?;
    if u.scheme()!="https"||u.host().is_none()||!u.username().is_empty()||u.password().is_some(){return Err("Invalid HTTPS calendar URL.");}
    if s.len()>4096{return Err("Invalid HTTPS calendar URL.");} Ok(s)
}
fn accounts(dir:&Path)->Res<Vec<PathBuf>>{
    let mut out=Vec::new();
    let entries=match fs::read_dir(dir){Ok(x)=>x,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(out),Err(_)=>return Err("Account store unavailable")};
    for e in entries{let e=e.map_err(|_|"Account store unavailable")?;let p=e.path();if p.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("dpapi"))&&e.file_type().map_err(|_|"Account store unavailable")?.is_file(){out.push(p);if out.len()>32{return Err("Too many accounts.");}}}
    out.sort(); Ok(out)
}
fn decrypt(p:&Path)->Res<dpapi::Secret>{
    let mut s=String::new(); File::open(p).map_err(|_|"Cannot open account")?.take(65537).read_to_string(&mut s).map_err(|_|"Cannot read account")?;
    dpapi::unprotect_ascii(&s)
}
fn load_accounts()->Res<Vec<dpapi::Secret>>{
    let paths=accounts(&root()?.join("calendar-accounts"))?;
    if paths.is_empty(){return Err("No saved accounts");}
    paths.iter().map(|p|{let s=decrypt(p)?;valid_url(std::str::from_utf8(s.bytes()).map_err(|_|"Invalid account")?)?;Ok(s)}).collect()
}
fn sync()->Res<()> {
    let secrets=load_accounts()?;
    let mut child=Command::new(engine()?).arg("--sync-stdin").creation_flags(0x08000000).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|_|"Cannot start Rust sync engine")?;
    let result=(||->Res<()> {let mut input=child.stdin.take().ok_or("Sync input unavailable")?;for s in &secrets{input.write_all(s.bytes()).and_then(|_|input.write_all(b"\n")).map_err(|_|"Sync input failed")?;}Ok(())})();
    drop(secrets);
    if result.is_err(){let _=child.kill();let _=child.wait();return result;}
    if child.wait().map_err(|_|"Sync engine wait failed")?.success(){Ok(())}else{Err("Sync engine failed; prior cache retained by engine")}
}
struct Com;
impl Com{fn init()->Res<Self>{unsafe{CoInitializeEx(None,COINIT_MULTITHREADED).ok().map_err(|_|"COM initialization failed")?;}Ok(Self)}}
impl Drop for Com{fn drop(&mut self){unsafe{CoUninitialize();}}}
fn sync_task()->Res<IRegisteredTask>{unsafe{
    let clsid=GUID::from_u128(0x0f87369f_a4e5_4cfc_bd3e_73e6154572dd); // TaskScheduler 2.0
    let s:ITaskService=CoCreateInstance(&clsid,None,CLSCTX_INPROC_SERVER).map_err(|_|"Task Scheduler unavailable")?;
    let v=VARIANT::default();s.Connect(&v,&v,&v,&v).map_err(|_|"Task Scheduler connect failed")?;
    s.GetFolder(&BSTR::from("\\")).and_then(|f|f.GetTask(&BSTR::from(SYNC))).map_err(|_|"Calendar sync task missing")
}}
fn auto(t:&IRegisteredTask)->Res<bool>{unsafe{Ok(t.Enabled().map_err(|_|"Cannot read sync state")?.0!=0)}}
fn status(t:&IRegisteredTask)->Res<String>{unsafe{
    let state=match t.State().map_err(|_|"Cannot read task state")?.0{1=>"Disabled",2=>"Queued",3=>"Ready",4=>"Running",_=>"Unknown"};
    let result=t.LastTaskResult().map_err(|_|"Cannot read task result")? as u32;
    let time=fs::metadata(root()?.join("calendar-events.tsv")).and_then(|m|m.modified()).map(|x|{let d:chrono::DateTime<chrono::Local>=x.into();d.format("%H:%M:%S").to_string()}).unwrap_or_else(|_|"never".into());
    Ok(format!("Cache {time} | {state} | Result {result}"))
}}
fn line(r:&mut impl Read,max:usize)->Res<String>{let mut v=Vec::new();loop{let mut b=[0];r.read_exact(&mut b).map_err(|_|"Invalid request.")?;if b[0]==10{return String::from_utf8(v).map_err(|_|"Invalid request.");}if !b[0].is_ascii_graphic()||v.len()>=max{return Err("Invalid request.");}v.push(b[0]);}}
fn action(r:&mut impl Read,t:&IRegisteredTask)->Res<String>{
    let op=line(r,16)?;
    match op.as_str(){
        "status"=>status(t),
        "sync"=>{if !auto(t)?{return Err("Enable auto sync before requesting a refresh.");}unsafe{t.Run(&VARIANT::default()).map_err(|_|"Cannot request sync")?;}Ok("Sync requested; refresh status to see the result.".into())},
        "toggle"=>{let enabled=auto(t)?;unsafe{t.SetEnabled(VARIANT_BOOL(if enabled{0}else{-1})).map_err(|_|"Cannot change auto sync")?;}status(t)},
        "add"=>{let name=line(r,40)?;let url=valid_url(&line(r,4096)?)?;if !name_ok(&name){return Err("Invalid account name.");}
            let dir=root()?.join("calendar-accounts");fs::create_dir_all(&dir).map_err(|_|"Account store unavailable")?;
            if accounts(&dir)?.len()>=32{return Err("Too many accounts.");}let path=dir.join(format!("{name}.dpapi"));
            let enc=dpapi::protect_ascii(url.as_bytes())?;
            let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|if e.kind()==std::io::ErrorKind::AlreadyExists{"Account already exists."}else{"Cannot save account"})?;
            if f.write_all(enc.as_bytes()).and_then(|_|f.sync_all()).is_err(){drop(f);let _=fs::remove_file(path);return Err("Cannot save account");}Ok("Account saved. Use Sync now to download events.".into())},
        "remove"=>{let name=line(r,40)?;if !name_ok(&name){return Err("Invalid account name.");}let dir=root()?.join("calendar-accounts");let list=accounts(&dir)?;
            if list.len()<=1{return Err("Final account cannot be removed.");}let path=dir.join(format!("{name}.dpapi"));
            if !list.iter().any(|p|p.file_name().and_then(|s|s.to_str()).zip(path.file_name().and_then(|s|s.to_str())).is_some_and(|(a,b)|a.eq_ignore_ascii_case(b))){return Err("Account not found.");}
            fs::remove_file(path).map_err(|_|"Cannot remove account")?;Ok("Account removed. Use Sync now to update the cache.".into())},
        _=>Err("Unknown operation.")
    }
}
fn broker()->Res<()> {
    let mut key=String::new();File::open(root()?.join("calendar-broker-id.txt")).map_err(|_|"Backend ID missing")?.take(128).read_to_string(&mut key).map_err(|_|"Invalid backend ID")?;
    let key=key.trim();if key.len()!=32||!key.bytes().all(|b|b.is_ascii_hexdigit()){return Err("Invalid backend ID");}
    let Some(mut p)=pipe::accept(&format!(r"\\.\pipe\WinRustCalendar-{key}"))? else{return Ok(());};
    let _com=Com::init()?;let task=sync_task()?;
    let result={let mut r=BufReader::new(&mut p);action(&mut r,&task)};
    let a=match auto(&task){Ok(true)=>"on",Ok(false)=>"off",_=>"unknown"};
    let (ok,msg)=match result{Ok(s)=>("ok",s),Err(e)=>("error",e.to_owned())};
    writeln!(p,"{a}\t{ok}\t{msg}").map_err(|_|"Pipe response failed")?;pipe::flush(&p)
}
fn check()->Res<()> {if !engine()?.is_file(){return Err("Existing sync engine missing");}let _=load_accounts()?;let _com=Com::init()?;let t=sync_task()?;let _=auto(&t)?;let _=status(&t)?;Ok(())}
fn main(){let result=pipe::require_limited().and_then(|_|match std::env::args().nth(1).as_deref(){Some("--broker")=>broker(),Some("--sync")=>sync(),Some("--check")=>check(),_=>Err("Invalid mode")});if result.is_err(){std::process::exit(1)}}
#[cfg(test)] mod tests{use super::*;#[test]fn names(){assert!(name_ok("Google_2"));assert!(!name_ok("../Google"));assert!(!name_ok(""));}#[test]fn urls(){assert!(valid_url("webcal://example.invalid/a").is_ok());assert!(valid_url("http://example.invalid/a").is_err());assert!(valid_url("https://u:p@example.invalid/a").is_err());}#[test]fn protocol(){assert_eq!(line(&mut &b"status\n"[..],16).unwrap(),"status");assert!(line(&mut &b"abc\n"[..],2).is_err());assert!(line(&mut &b"a b\n"[..],16).is_err());}}
