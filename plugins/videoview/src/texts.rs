//! The guard of PLAN 3.7: every user-visible text goes through `t!` / `tf!` with all five languages. The macros themselves do not force
//! `ja:`, `pt:` and `zh:` (a missing one silently shows English), so this test reads the crate's own sources and fails on any `t!(` or
//! `tf!(` call that lacks one. It reads only `src/` of this crate, never a user file. Codec names, file names and numbers are not
//! texts and need no `t!`.
//!
//! The sources are read with comments and the inside of string and character literals blanked, so an example in a doc comment, or a
//! `"t!(..."` in a test, is not taken for a call.

/// `src` with comments and the insides of string and character literals replaced by spaces: same length, line breaks kept.
fn mask(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let blank = |out: &mut [u8], from: usize, to: usize| {
        for k in from..to.min(out.len()) {
            if out[k] != b'\n' && out[k] != b'\r' {
                out[k] = b' ';
            }
        }
    };
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let find = |from: usize, pat: &[u8]| (from..b.len()).find(|&k| b[k..].starts_with(pat)).unwrap_or(b.len());
    let mut i = 0;
    while i < b.len() {
        // a "b" before the "r" is the byte-string prefix, not the end of a name
        let prev_ident = i > 0 && ident(b[i - 1]) && !(b[i - 1] == b'b' && (i < 2 || !ident(b[i - 2])));
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let e = find(i, b"\n");
                blank(&mut out, i, e);
                i = e;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let e = (find(i + 2, b"*/") + 2).min(b.len());
                blank(&mut out, i, e);
                i = e;
            }
            // r"..", r#".."#, and b"..", br".." (the prefix letters are code)
            b'r' if !prev_ident && matches!(b.get(i + 1), Some(b'"' | b'#')) => {
                let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
                if b.get(i + 1 + hashes) != Some(&b'"') {
                    i += 1;
                    continue;
                }
                let mut close = vec![b'"'];
                close.extend(std::iter::repeat_n(b'#', hashes));
                let from = i + 2 + hashes;
                let e = find(from, &close);
                blank(&mut out, from, e);
                i = (e + close.len()).min(b.len());
            }
            b'"' => {
                let mut k = i + 1;
                while k < b.len() && b[k] != b'"' {
                    k += if b[k] == b'\\' { 2 } else { 1 };
                }
                blank(&mut out, i + 1, k);
                i = (k + 1).min(b.len());
            }
            b'\'' => {
                // a character literal ('x', '\n', '(') or a lifetime ('a): a literal closes within a character or an escape
                let rest = &src[i + 1..];
                let closes = match rest.chars().next() {
                    Some('\\') => rest[1..].find('\'').map(|n| n + 1),
                    Some(ch) => (rest[ch.len_utf8()..].starts_with('\'')).then_some(ch.len_utf8()),
                    None => None,
                };
                match closes {
                    Some(n) => {
                        blank(&mut out, i + 1, i + 1 + n);
                        i += n + 2;
                    }
                    None => i += 1,
                }
            }
            _ => i += 1,
        }
    }
    String::from_utf8(out).expect("blanking whole literals keeps the text valid")
}

/// Whether `args` (the top level of a macro call, literals blanked) holds the label `name:` (and not a path `name::`).
fn has_label(args: &str, name: &str) -> bool {
    let b = args.as_bytes();
    args.match_indices(name).any(|(i, _)| {
        let before = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
        let after = &args[i + name.len()..];
        before && after.trim_start().starts_with(':') && !after.trim_start().starts_with("::")
    })
}

/// The calls of `t!` and `tf!` in `src` that lack a language: `(line, call's name)`.
fn incomplete(src: &str) -> Vec<(usize, &'static str)> {
    let masked = mask(src);
    let b = masked.as_bytes();
    let mut bad = Vec::new();
    for (name, open) in [("t", "t!("), ("tf", "tf!(")] {
        for (at, _) in masked.match_indices(open) {
            if at > 0 && (b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_') {
                continue; // `format!(`, `assert!(`: the name only ends in ours
            }
            // the call's own arguments: what stands at depth 1 up to the closing bracket
            let (mut depth, mut top) = (1, String::new());
            for c in masked[at + open.len()..].chars() {
                match c {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    break;
                }
                top.push(if depth == 1 { c } else { ' ' });
            }
            if !["ja", "pt", "zh"].iter().all(|l| has_label(&top, l)) {
                bad.push((masked[..at].matches('\n').count() + 1, name));
            }
        }
    }
    bad.sort_unstable();
    bad
}

fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

mod tests {
    use super::*;

    #[test]
    fn every_text_of_the_crate_has_all_five_languages() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        rust_files(&src, &mut files);
        assert!(files.len() >= 30, "the crate's sources were not found: {}", files.len());
        let mut calls = 0;
        let mut missing = Vec::new();
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            calls += mask(&text).matches("t!(").count();
            for (line, name) in incomplete(&text) {
                missing.push(format!("{}:{line}: {name}!(..) lacks ja:, pt: or zh:", f.strip_prefix(&src).unwrap().display()));
            }
        }
        assert!(calls > 0, "no t!( call found at all: the scan is blind");
        assert!(missing.is_empty(), "texts without all five languages:\n{}", missing.join("\n"));
    }

    #[test]
    fn the_scan_tells_a_complete_call_from_an_incomplete_one() {
        let good = r#"let a = t!("да", "yes", ja: "はい", pt: "sim", zh: "是");"#;
        assert!(incomplete(good).is_empty());
        // a call over several lines, a nested call and a text with brackets and quotes in it
        let wide = "let a = tf!(\n    \"{} (шт)\",\n    \"{} (pcs)\",\n    ja: \"{} 個\",\n    pt: \"{} un.\",\n    zh: \"{} 个\",\n    f(1, '('),\n);";
        assert!(incomplete(wide).is_empty());
        // two languages only, one language missing, the third only inside a string, a label that is a path
        assert_eq!(incomplete("let a = t!(\"да\", \"yes\");"), vec![(1, "t")]);
        assert_eq!(incomplete("x;\nlet a = t!(\"a\", \"b\", ja: \"c\", pt: \"d\");"), vec![(2, "t")]);
        assert_eq!(incomplete("let a = tf!(\"a\", \"b\", ja: \"c\", pt: \"d\", \"zh: e\");"), vec![(1, "tf")]);
        assert_eq!(incomplete("let a = t!(\"a\", \"b\", ja: \"c\", pt: \"d\", zh::E);"), vec![(1, "t")]);
        // not calls: another macro that ends in the same letters, an example in a comment, and one in a string
        assert!(incomplete("let a = format!(\"{}\", 1); // t!(\"a\", \"b\")\n/// t!(\"a\", \"b\")\nlet s = \"t!(1)\";").is_empty());
        assert!(incomplete("let c = '\"'; let a = t!(\"a\", \"b\", ja: \"c\", pt: \"d\", zh: \"e\");").is_empty());
    }
}
