use super::*;
use std::io::Read;

fn sample(n: usize, seed: u32) -> Vec<u8> {
    // text-like data with repeats, so matches and several symbol lengths all occur
    let words = ["alpha", "beta", "gamma", "delta", "epsilon", " ", "\n", "0123456789", "zip"];
    let (mut s, mut v) = (seed, Vec::new());
    while v.len() < n {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        v.extend_from_slice(words[(s >> 24) as usize % words.len()].as_bytes());
        if s >> 20 & 7 == 0 {
            v.push((s >> 8) as u8);
        }
    }
    v.truncate(n);
    v
}

fn noise(n: usize) -> Vec<u8> {
    let mut s = 12345u32;
    (0..n).map(|_| { s = s.wrapping_mul(1103515245).wrapping_add(12345); (s >> 16) as u8 }).collect()
}

fn round(data: &[u8]) {
    let z = deflate(data);
    let mut back = vec![];
    let (crc, n) = inflate(&z[..], &mut back, &mut |_| true).unwrap();
    assert_eq!(back, data);
    assert_eq!((crc, n), (crc32(0, data), data.len() as u64));
}

#[test]
fn crc_known_value() {
    assert_eq!(crc32(0, b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(crc32(0, b"1234"), b"56789"), 0xCBF4_3926);
}

#[test]
fn deflate_round_trips() {
    round(b"");
    round(b"a");
    round(b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    round(&sample(10_000, 1));
    round(&sample(3_000_000, 2)); // several chunks
    round(&noise(200_000)); // stored blocks
    round(&vec![7u8; 300_000]);
    let mut mixed = sample(100_000, 3);
    mixed.extend(noise(70_000));
    mixed.extend(sample(100_000, 4));
    round(&mixed);
}

#[test]
fn compresses_text_and_does_not_grow_noise() {
    let t = sample(1_000_000, 5);
    assert!(deflate(&t).len() < t.len() / 3, "text should shrink a lot");
    let n = noise(1_000_000);
    assert!(deflate(&n).len() < n.len() + 1000, "noise stays near its size");
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("zipx-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn archive_round_trip_and_sizes() {
    let d = tmp("rt");
    fs::write(d.join("text.txt"), sample(500_000, 6)).unwrap();
    fs::write(d.join("noise.bin"), noise(100_000)).unwrap();
    fs::write(d.join("empty"), b"").unwrap();
    fs::write(d.join("big.txt"), sample(2_500_000, 7)).unwrap();
    let mut w = Writer::new(fs::File::create(d.join("o.zip")).unwrap());
    w.add_dir("dir", (0, 0x21)).unwrap();
    for n in ["text.txt", "noise.bin", "empty"] {
        w.add_prepared(prepare(format!("dir/{n}"), &d.join(n)).unwrap()).unwrap();
    }
    let mut seen = 0;
    w.add_stream("dir/big.txt".into(), &d.join("big.txt"), |n| { seen += n; true }).unwrap();
    assert_eq!(seen, 2_500_000);
    w.finish().unwrap();
    extract(&d.join("o.zip"), &d.join("back"), |_| {}, |_| true).unwrap();
    for n in ["text.txt", "noise.bin", "empty", "big.txt"] {
        assert_eq!(fs::read(d.join(n)).unwrap(), fs::read(d.join("back/dir").join(n)).unwrap(), "{n}");
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn rejects_zip_slip_and_damage() {
    let o = Path::new(r"C:\x\out");
    assert!(safe_path(o, "../evil.txt").is_err());
    assert!(safe_path(o, r"a\..\..\evil.txt").is_err());
    assert!(safe_path(o, "C:/evil.txt").is_err());
    assert!(safe_path(o, "a:b.txt").is_err());
    assert_eq!(safe_path(o, "/abs/ok.txt").unwrap(), Some(o.join("abs").join("ok.txt")));
    assert_eq!(safe_path(o, "").unwrap(), None);
    // a flipped byte in the data is caught by the checksum or by the decoder
    let d = tmp("bad");
    fs::write(d.join("a.txt"), sample(50_000, 8)).unwrap();
    let mut w = Writer::new(fs::File::create(d.join("o.zip")).unwrap());
    w.add_prepared(prepare("a.txt".into(), &d.join("a.txt")).unwrap()).unwrap();
    w.finish().unwrap();
    let mut b = fs::read(d.join("o.zip")).unwrap();
    b[200] ^= 0x55;
    fs::write(d.join("bad.zip"), b).unwrap();
    assert!(extract(&d.join("bad.zip"), &d.join("out"), |_| {}, |_| true).is_err());
    assert!(extract(&d.join("a.txt"), &d.join("out2"), |_| {}, |_| true).is_err(), "not an archive");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn matches_reach_across_chunks() {
    // the second chunk starts with the 20 KB that ended the first: the window carries over
    let tail = sample(20_000, 11);
    let mut d = sample(CHUNK - tail.len(), 12);
    d.extend(&tail);
    d.extend(&tail);
    d.extend(sample(5000, 13));
    round(&d);
    let (a, b) = (deflate(&d).len(), deflate(&d[..CHUNK]).len() + deflate(&d[CHUNK..]).len());
    assert!(a + 3_000 < b, "{a} vs {b}: the repeat should cost almost nothing");
}

#[test]
fn random_looking_data_is_stored_fast() {
    let n = noise(3_000_000);
    let t = std::time::Instant::now();
    let z = deflate(&n);
    assert!(z.len() < n.len() + 400, "stored blocks add only headers");
    assert!(t.elapsed() < std::time::Duration::from_millis(500));
    round(&n);
}

#[test]
fn zip64_fields_with_a_small_limit() {
    let d = tmp("z64");
    fs::write(d.join("a.txt"), sample(5000, 21)).unwrap();
    fs::write(d.join("b.txt"), sample(9000, 22)).unwrap();
    let mut w = Writer::new(fs::File::create(d.join("o.zip")).unwrap()).with_limit(100);
    w.add_dir("dir", (0, 0x21)).unwrap();
    w.add_prepared(prepare("dir/a.txt".into(), &d.join("a.txt")).unwrap()).unwrap();
    w.add_stream("dir/b.txt".into(), &d.join("b.txt"), |_| true).unwrap(); // data descriptor with 8-byte sizes
    w.finish().unwrap();
    extract(&d.join("o.zip"), &d.join("back"), |_| {}, |_| true).unwrap();
    assert_eq!(fs::read(d.join("a.txt")).unwrap(), fs::read(d.join("back/dir/a.txt")).unwrap());
    assert_eq!(fs::read(d.join("b.txt")).unwrap(), fs::read(d.join("back/dir/b.txt")).unwrap());
    // an independent reader finds the same through the ZIP64 directory
    let mut z = zip::ZipArchive::new(fs::File::open(d.join("o.zip")).unwrap()).unwrap();
    for (n, f) in [("dir/a.txt", "a.txt"), ("dir/b.txt", "b.txt")] {
        let mut got = vec![];
        z.by_name(n).unwrap().read_to_end(&mut got).unwrap();
        assert_eq!(got, fs::read(d.join(f)).unwrap(), "{n}");
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn times_survive_a_round_trip() {
    let d = tmp("time");
    fs::create_dir(d.join("sub")).unwrap();
    fs::write(d.join("sub/f.txt"), b"x").unwrap();
    let then = UNIX_EPOCH + Duration::from_secs(1_500_000_000); // 2017-07-14, even seconds
    let f = fs::OpenOptions::new().write(true).open(d.join("sub/f.txt")).unwrap();
    f.set_modified(then).unwrap();
    drop(f);
    set_mtime(&d.join("sub"), then);
    let mut w = Writer::new(fs::File::create(d.join("o.zip")).unwrap());
    w.add_dir("sub", dos_time(&d.join("sub"))).unwrap();
    w.add_prepared(prepare("sub/f.txt".into(), &d.join("sub/f.txt")).unwrap()).unwrap();
    w.finish().unwrap();
    extract(&d.join("o.zip"), &d.join("back"), |_| {}, |_| true).unwrap();
    for p in ["back/sub/f.txt", "back/sub"] {
        let got = fs::metadata(d.join(p)).unwrap().modified().unwrap();
        assert_eq!(got, then, "{p}");
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn old_dos_names_and_cancel() {
    assert_eq!(CP437_HIGH.chars().count(), 128);
    assert_eq!(decode_name(&[0x82, b'a', 0x94], 0), "éaö");
    assert_eq!(decode_name("é.txt".as_bytes(), 0), "é.txt");
    assert_eq!(decode_name(&[b'a', 0xFF], 0x800), "a\u{FFFD}");
    let d = tmp("cancel");
    fs::write(d.join("a.txt"), sample(3_000_000, 31)).unwrap();
    let mut w = Writer::new(fs::File::create(d.join("o.zip")).unwrap());
    w.add_prepared(prepare("a.txt".into(), &d.join("a.txt")).unwrap()).unwrap();
    w.finish().unwrap();
    let (mut total, mut seen) = (0, 0);
    let r = extract(&d.join("o.zip"), &d.join("out"), |t| total = t, |n| { seen += n; false });
    assert_eq!(r, Err("cancelled".to_string()));
    assert_eq!(total, 3_000_000);
    assert!(seen > 0 && seen < 3_000_000);
    let mut w = Writer::new(fs::File::create(d.join("p.zip")).unwrap());
    let e = w.add_stream("a.txt".into(), &d.join("a.txt"), |_| false).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::Interrupted);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_file_that_fails_while_extracting_is_not_left_half_written_and_cannot_outgrow_its_declared_size() {
    let d = tmp("partial");
    fs::write(d.join("a.txt"), sample(300_000, 5)).unwrap();
    let mut w = Writer::new(fs::File::create(d.join("o.zip")).unwrap());
    w.add_prepared(prepare("a.txt".into(), &d.join("a.txt")).unwrap()).unwrap();
    w.finish().unwrap();
    let good = fs::read(d.join("o.zip")).unwrap();
    // cancelled in the middle: the partial file is removed
    let r = extract(&d.join("o.zip"), &d.join("c"), |_| {}, |_| false);
    assert_eq!(r, Err("cancelled".to_string()));
    assert!(!d.join("c/a.txt").exists(), "a cancelled extract leaves no half file");
    // the central directory claims a smaller size than the data inflates to: stopped at the declared size, file removed
    let at = good.windows(4).rposition(|w| w == [0x50, 0x4b, 0x01, 0x02]).unwrap();
    let mut lying = good.clone();
    lying[at + 24..at + 28].copy_from_slice(&1000u32.to_le_bytes());
    fs::write(d.join("lie.zip"), &lying).unwrap();
    let mut seen = 0;
    let r = extract(&d.join("lie.zip"), &d.join("l"), |_| {}, |n| { seen += n; true });
    assert!(r.is_err() && r.unwrap_err().contains("longer than the entry says"));
    assert!(!d.join("l/a.txt").exists());
    assert!(seen <= 1000, "no more than the declared size was written ({seen})");
    // a wrong checksum: the file is removed too
    let mut bad = good.clone();
    bad[at + 16] ^= 0xff;
    fs::write(d.join("bad.zip"), &bad).unwrap();
    let r = extract(&d.join("bad.zip"), &d.join("b"), |_| {}, |_| true);
    assert!(r.unwrap_err().contains("damaged"));
    assert!(!d.join("b/a.txt").exists());
    // the honest archive still extracts
    extract(&d.join("o.zip"), &d.join("g"), |_| {}, |_| true).unwrap();
    assert_eq!(fs::read(d.join("g/a.txt")).unwrap(), sample(300_000, 5));
    let _ = fs::remove_dir_all(&d);
}

/// Review finding: a file already in the target folder was truncated by the entry of the same name, and removed if that entry failed.
#[test]
fn extracting_never_overwrites_or_removes_a_file_that_is_already_there() {
    let d = tmp("exists");
    fs::write(d.join("a.txt"), sample(1000, 6)).unwrap();
    let mut w = Writer::new(fs::File::create(d.join("o.zip")).unwrap());
    w.add_prepared(prepare("a.txt".into(), &d.join("a.txt")).unwrap()).unwrap();
    w.finish().unwrap();
    let good = fs::read(d.join("o.zip")).unwrap();
    let mut bad = good.clone();
    let at = good.windows(4).rposition(|w| w == [0x50, 0x4b, 0x01, 0x02]).unwrap();
    bad[at + 16] ^= 0xff; // a wrong checksum: this entry would fail after it was written
    fs::write(d.join("bad.zip"), &bad).unwrap();
    for z in ["o.zip", "bad.zip"] {
        fs::create_dir_all(d.join("out")).unwrap();
        fs::write(d.join("out/a.txt"), "theirs").unwrap();
        let e = extract(&d.join(z), &d.join("out"), |_| {}, |_| true).unwrap_err();
        assert!(e.contains("already exists"), "{e}");
        assert_eq!(fs::read_to_string(d.join("out/a.txt")).unwrap(), "theirs", "{z}");
        fs::remove_dir_all(d.join("out")).unwrap();
    }
    // into a new folder it still works, and a failing entry still removes its own half file
    extract(&d.join("o.zip"), &d.join("new"), |_| {}, |_| true).unwrap();
    assert_eq!(fs::read(d.join("new/a.txt")).unwrap(), sample(1000, 6));
    assert!(extract(&d.join("bad.zip"), &d.join("new2"), |_| {}, |_| true).is_err() && !d.join("new2/a.txt").exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn browses_an_archive_like_folders() {
    let d = tmp("browse");
    for (n, c) in [("a.txt", "A"), ("b.txt", "BB")] {
        fs::write(d.join(n), c).unwrap();
    }
    let mut w = Writer::new(fs::File::create(d.join("o.zip")).unwrap());
    w.add_prepared(prepare("top.txt".into(), &d.join("a.txt")).unwrap()).unwrap();
    w.add_prepared(prepare("dir/sub/deep.txt".into(), &d.join("b.txt")).unwrap()).unwrap(); // no entry for dir/ or dir/sub/
    w.add_prepared(prepare("dir/mid.txt".into(), &d.join("a.txt")).unwrap()).unwrap();
    w.add_dir("empty", (0, 0x21)).unwrap();
    w.finish().unwrap();
    let z = d.join("o.zip");
    let names = |inner: &str| list_dir(&z, inner).unwrap().into_iter().map(|i| format!("{}{}", i.name, if i.dir { "/" } else { "" })).collect::<Vec<_>>();
    assert_eq!(names(""), ["dir/", "empty/", "top.txt"]);
    assert_eq!(names("dir"), ["mid.txt", "sub/"]);
    assert_eq!(names("dir/sub"), ["deep.txt"]);
    assert!(names("nope").is_empty());
    assert_eq!(list_dir(&z, "dir/sub").unwrap()[0].size, 1 + 1);
    // taking things out: a file, and (as another selection) a folder with what is in it, each under its own name
    extract_some(&z, &["dir/sub/deep.txt".to_string()], &d.join("o1")).unwrap();
    extract_some(&z, &["dir".to_string(), "top.txt".to_string()], &d.join("o2")).unwrap();
    assert_eq!(fs::read_to_string(d.join("o1/deep.txt")).unwrap(), "BB");
    assert_eq!(fs::read_to_string(d.join("o2/dir/sub/deep.txt")).unwrap(), "BB");
    assert!(d.join("o2/dir/mid.txt").is_file() && d.join("o2/top.txt").is_file() && !d.join("o2/empty").exists());
    // paths into the archive
    assert_eq!(split_zip(&z.join("dir").join("sub")), Some((z.clone(), "dir/sub".to_string())));
    assert_eq!(split_zip(&z), Some((z.clone(), String::new())));
    assert_eq!(split_zip(&d), None);
    let _ = fs::remove_dir_all(&d);
}

/// By hand: `cargo test -p rust-explorer --release zipx::tests::bench -- --ignored --nocapture`. Ours against the zip crate (miniz_oxide) on the repo's sources.
#[test]
#[ignore]
fn bench() {
    use std::io::Write;
    let mut text = vec![];
    let mut stack = vec![PathBuf::from(r"..\\..\\plugins"), PathBuf::from(r"..\\..\\src")];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() && p.file_name().is_some_and(|n| n != "target") {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "rs") {
                text.extend(fs::read(p).unwrap());
            }
        }
    }
    let mut exe = fs::read(r"C:\Windows\System32\kernel32.dll").unwrap_or_default();
    exe.truncate(2 << 20);
    for (name, data) in [("sources", text), ("dll", exe), ("noise", noise(2 << 20))] {
        if data.is_empty() {
            continue;
        }
        let t = std::time::Instant::now();
        let ours = deflate(&data);
        let t_ours = t.elapsed();
        let t = std::time::Instant::now();
        let mut w = zip::ZipWriter::new(io::Cursor::new(vec![]));
        w.start_file("a", zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
        w.write_all(&data).unwrap();
        let theirs = w.finish().unwrap().into_inner().len();
        let t_theirs = t.elapsed();
        let t = std::time::Instant::now();
        let mut back = vec![];
        inflate(&ours[..], &mut back, &mut |_| true).unwrap();
        println!("BENCH {name} {} B: ours {} B in {:?} (inflate {:?}), zip crate {} B in {:?}", data.len(), ours.len(), t_ours, t.elapsed(), theirs, t_theirs);
    }
}
