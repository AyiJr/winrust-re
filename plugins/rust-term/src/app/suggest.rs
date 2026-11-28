//! "Did you mean ...": what a command that the shell did not know is probably meant to be. The first word of a failed command is compared
//! with the names of the commands the machine has and the first words of what was run before; a close one (one or two letters off) is
//! offered with the rest of the line unchanged.

/// How many letters a word may be off and still be taken for another.
const MAX_DISTANCE: usize = 2;

/// The edit distance of two words (a letter inserted, left out, changed, or two neighbours swapped), case ignored.
#[must_use]
pub fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, v) in d[0].iter_mut().enumerate() {
        *v = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    d[a.len()][b.len()]
}

/// The name among `names` closest to `word`, if one is near enough; the first of equals wins, so the order of `names` is the preference.
#[must_use]
pub fn closest<'a>(word: &str, names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut best: Option<(&str, usize)> = None;
    for n in names {
        let d = distance(word, n);
        if d > 0 && d <= MAX_DISTANCE && d < word.chars().count() && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((n, d));
        }
    }
    best.map(|(n, _)| n)
}

/// The words of a failed command's complaint that say the command itself is unknown (PowerShell, Command Prompt, a Linux shell).
fn says_unknown(output: &str) -> bool {
    let low = output.to_lowercase();
    low.contains("is not recognized") || low.contains("command not found") || low.contains("not found")
}

/// The line to offer for a command that failed: `cmd` with its first word replaced by the closest known one. `output` is what the
/// command wrote, `known` the commands the machine has and `history` what was run before (the history is tried first).
#[must_use]
pub fn did_you_mean(cmd: &str, output: &str, exit: Option<i32>, known: &[String], history: &[String]) -> Option<String> {
    if exit.is_none_or(|c| c == 0 || c == 130) || !says_unknown(output) {
        return None;
    }
    let word = cmd.split_whitespace().next()?;
    if word.contains(['\\', '/', ':']) || known.iter().any(|k| k.eq_ignore_ascii_case(word)) {
        return None;
    }
    let firsts = history.iter().filter_map(|h| h.split_whitespace().next());
    let pick = closest(word, firsts.chain(known.iter().map(String::as_str)))?;
    let rest = cmd.trim_start()[word.len()..].to_owned();
    Some(format!("{pick}{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Vec<String> {
        ["cargo", "cat", "cd", "git", "ls", "rg"].iter().map(|s| (*s).to_owned()).collect()
    }

    const NOT_RECOGNIZED: &str = "carg: The term 'carg' is not recognized as a name of a cmdlet, function, script file, or executable program.";

    #[test]
    fn distance_counts_the_edits() {
        assert_eq!(distance("carg", "cargo"), 1);
        assert_eq!(distance("cargo", "cargo"), 0);
        assert_eq!(distance("CARGO", "cargo"), 0);
        assert_eq!(distance("gti", "git"), 1, "two letters swapped is one edit");
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("kitten", "sitting"), 3);
    }

    #[test]
    fn a_mistyped_command_gets_the_nearest_known_one_with_its_arguments() {
        assert_eq!(did_you_mean("carg test", NOT_RECOGNIZED, Some(1), &known(), &[]).as_deref(), Some("cargo test"));
        assert_eq!(did_you_mean("gti status -s", "gti: command not found", Some(127), &known(), &[]).as_deref(), Some("git status -s"));
    }

    #[test]
    fn what_was_run_before_is_preferred() {
        let hist = vec!["cargs build".to_owned()];
        assert_eq!(did_you_mean("carg x", NOT_RECOGNIZED, Some(1), &known(), &hist).as_deref(), Some("cargs x"));
    }

    #[test]
    fn nothing_is_offered_for_a_command_that_ran_or_one_that_is_known_or_one_that_is_far() {
        assert_eq!(did_you_mean("carg test", NOT_RECOGNIZED, Some(0), &known(), &[]), None, "it worked");
        assert_eq!(did_you_mean("carg test", NOT_RECOGNIZED, Some(130), &known(), &[]), None, "it was stopped");
        assert_eq!(did_you_mean("cargo nope", "error: no such command", Some(101), &known(), &[]), None, "cargo is there, its argument is wrong");
        assert_eq!(did_you_mean("cargo nope", NOT_RECOGNIZED, Some(1), &known(), &[]), None, "a known command is never second-guessed");
        assert_eq!(did_you_mean("zzzzzz", "zzzzzz: command not found", Some(127), &known(), &[]), None);
        assert_eq!(did_you_mean(r"C:\tools\carg.exe", NOT_RECOGNIZED, Some(1), &known(), &[]), None, "a path is not a typo");
    }

    #[test]
    fn a_short_word_is_not_taken_for_anything() {
        assert_eq!(closest("x", ["a", "b"]), None);
        assert_eq!(closest("c", ["cd"]), None, "a single letter would be matched by everything");
    }

    #[test]
    fn the_closer_one_wins_and_the_first_of_equals() {
        assert_eq!(closest("cat", ["cut", "cart", "cat2"]), Some("cut"));
        assert_eq!(closest("gti", ["git", "gtk"]), Some("git"));
    }
}
