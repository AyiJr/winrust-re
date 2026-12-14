//! Step 1.1. Pure text of times: mm:ss and h:mm:ss (`VP:336`), the time left ("−12:31", `VP:550`), the speed label ("1×", "1,5×" with a
//! comma in Russian and Portuguese, `VP:409`), the subtitle delay label ("+0,3 с", `VP:499`) and the jump label of the HUD ("+10 с",
//! `VP:404`), per language. Tested without a window.
use winrust_common::Lang;

/// The minus of the mockup's labels (U+2212), not a hyphen.
const MINUS: char = '−';

/// `mm:ss`, or `h:mm:ss` from one hour; the fraction of a second is dropped, not rounded (`VP:336`). Negative and non-finite times are 0.
pub fn time(seconds: f64) -> String {
    let t = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

/// The time left as the time button shows it with "remaining" on: "−01:03" (`VP:550`).
pub fn remaining(position: f64, duration: f64) -> String {
    format!("{MINUS}{}", time(duration - position))
}

/// The decimal separator of the language: a comma in Russian and Portuguese, a dot elsewhere (`dot!`).
fn separator(text: String, lang: Lang) -> String {
    if matches!(lang, Lang::Ru | Lang::Pt) { text.replace('.', ",") } else { text }
}

/// "1×", "0.75×" ("0,75×" in Russian and Portuguese).
pub fn speed(value: f32, lang: Lang) -> String {
    // the f32 itself is printed: widened to f64 a 1.1 would become 1.100000023841858
    separator(format!("{value}×"), lang)
}

/// The unit of a delay or a jump: seconds.
fn unit() -> &'static str {
    t!("с", "s", ja: "秒", pt: "s", zh: "秒")
}

/// A number of tenths with its sign and its tenth: "+0.3", "−1.0", and plain "0.0" for zero (`VP:499`).
fn signed_tenths(tenths: i64, lang: Lang) -> String {
    let sign = match tenths {
        1.. => "+",
        0 => "",
        _ => "−",
    };
    separator(format!("{sign}{}.{}", tenths.abs() / 10, tenths.abs() % 10), lang)
}

/// The subtitle delay as the popover shows it: "+0,3 с", "−1,0 с", "0,0 с". The value is taken to the nearest tenth first, so a
/// delay that rounds to nothing carries no sign.
pub fn delay(value: f64) -> String {
    delay_in(value, lang!(), unit())
}

fn delay_in(value: f64, lang: Lang, unit: &str) -> String {
    format!("{} {unit}", signed_tenths((value * 10.0).round() as i64, lang))
}

/// The HUD text of a jump: "+10 с", "−30 с" (`VP:404`); a whole number of seconds.
pub fn jump(seconds: f64) -> String {
    format!("{}{} {}", if seconds < 0.0 { MINUS } else { '+' }, seconds.abs().round() as u64, unit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_elapsed_time_like_the_mockup() {
        assert_eq!(time(0.0), "00:00");
        assert_eq!(time(-2.0), "00:00");
        assert_eq!(time(f64::NAN), "00:00");
        assert_eq!(time(65.9), "01:05");
        assert_eq!(time(3599.99), "59:59");
        assert_eq!(time(3600.0), "1:00:00");
        assert_eq!(time(3661.0), "1:01:01");
        assert_eq!(time(36000.0), "10:00:00");
    }

    #[test]
    fn formats_the_time_left_with_the_true_minus() {
        assert_eq!(remaining(17.0, 80.0), "−01:03");
        assert_eq!(remaining(0.0, 4331.0), "−1:12:11");
        assert_eq!(remaining(90.0, 80.0), "−00:00");
        assert_eq!(remaining(80.0, 80.0), "−00:00");
    }

    #[test]
    fn formats_speed_for_each_language() {
        assert_eq!(speed(1.25, Lang::Ru), "1,25×");
        assert_eq!(speed(1.5, Lang::En), "1.5×");
        assert_eq!(speed(1.0, Lang::Ja), "1×");
        assert_eq!(speed(0.75, Lang::Pt), "0,75×");
        assert_eq!(speed(2.0, Lang::Zh), "2×");
        assert_eq!(speed(0.5, Lang::Ru), "0,5×");
        // a speed that is not a power of two is not smeared by the widening of the float
        assert_eq!(speed(1.1, Lang::En), "1.1×");
    }

    #[test]
    fn formats_the_subtitle_delay_for_each_language() {
        // the tests run in Russian
        assert_eq!(delay(0.3), "+0,3 с");
        assert_eq!(delay(-1.0), "−1,0 с");
        assert_eq!(delay(0.0), "0,0 с");
        assert_eq!(delay(12.5), "+12,5 с");
        assert_eq!(delay_in(-0.2, Lang::En, "s"), "−0.2 s");
        assert_eq!(delay_in(0.1, Lang::Pt, "s"), "+0,1 s");
        assert_eq!(delay_in(0.1, Lang::Zh, "秒"), "+0.1 秒");
        assert_eq!(delay_in(0.0, Lang::Ja, "秒"), "0.0 秒");
        // the float noise of repeated 0.1 steps, and a value that rounds to nothing
        assert_eq!(delay_in(0.1 + 0.1 + 0.1, Lang::En, "s"), "+0.3 s");
        assert_eq!(delay_in(-0.04, Lang::En, "s"), "0.0 s");
        assert_eq!(delay_in(-0.0, Lang::En, "s"), "0.0 s");
    }

    #[test]
    fn formats_the_jump_of_the_hud() {
        assert_eq!(jump(10.0), "+10 с");
        assert_eq!(jump(-30.0), "−30 с");
    }
}
