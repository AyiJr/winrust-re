//! Sizes as the design writes them (`sz` of the mockup), in binary units as Windows' own Disk Management does: under 1 GB in whole
//! MB, from 1000 GB in TB with two decimals, else GB with at most one. The decimal mark and the unit names follow the language.
use winrust_common::Lang;

pub const MIB: u64 = 1 << 20;
pub const GIB: u64 = 1 << 30;

fn units(l: Lang) -> [&'static str; 3] {
    match l {
        Lang::Ru => ["МБ", "ГБ", "ТБ"],
        _ => ["MB", "GB", "TB"],
    }
}

fn mark(l: Lang) -> char {
    if matches!(l, Lang::Ru | Lang::Pt) { ',' } else { '.' }
}

/// `n` bytes in the language `l`.
pub fn text_in(n: u64, l: Lang) -> String {
    let [mb, gb, tb] = units(l);
    let g = n as f64 / GIB as f64;
    let s = if g < 1.0 {
        format!("{} {mb}", (g * 1024.0).round() as u64)
    } else if g >= 1000.0 {
        format!("{:.2} {tb}", g / 1024.0)
    } else {
        let t = (g * 10.0).round() / 10.0;
        if t.fract() == 0.0 { format!("{t:.0} {gb}") } else { format!("{t:.1} {gb}") }
    };
    s.replace('.', &mark(l).to_string())
}

/// `n` bytes in the language of the program.
pub fn text(n: u64) -> String {
    text_in(n, lang!())
}

/// The unit of the size field in the dialogs.
pub fn gb_unit() -> &'static str {
    units(lang!())[1]
}

/// What a whole number of GB on the slider means in bytes, between the system's `min` and `max`: the ends are the system's own
/// numbers, so "Minimum" is never a byte under what Windows allows and "Maximum" never a byte over.
pub fn bytes_for(gb: u64, min: u64, max: u64) -> u64 {
    let (lo, hi) = gb_range(min, max);
    if gb <= lo {
        min
    } else if gb >= hi {
        max
    } else {
        gb * GIB
    }
}

/// The whole GB the slider runs between: the minimum rounded up, the maximum down (one value when they are within a GB).
pub fn gb_range(min: u64, max: u64) -> (u64, u64) {
    let lo = min.div_ceil(GIB);
    let hi = (max / GIB).max(lo);
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gb(x: f64) -> u64 {
        (x * GIB as f64) as u64
    }

    #[test]
    fn sizes_read_as_in_the_design() {
        let en = |n| text_in(n, Lang::En);
        assert_eq!(en(gb(0.1)), "102 MB");
        assert_eq!(en(gb(0.9)), "922 MB");
        assert_eq!(en(gb(930.0)), "930 GB");
        assert_eq!(en(gb(1.54)), "1.5 GB");
        assert_eq!(en(gb(999.96)), "1000 GB");
        assert_eq!(en(gb(1863.0)), "1.82 TB");
        assert_eq!(en(0), "0 MB");
        assert_eq!(text_in(gb(1863.0), Lang::Ru), "1,82 ТБ");
        assert_eq!(text_in(gb(132.5), Lang::Ru), "132,5 ГБ");
        assert_eq!(text_in(gb(132.5), Lang::Pt), "132,5 GB");
        assert_eq!(text_in(gb(132.5), Lang::Ja), "132.5 GB");
        assert_eq!(text_in(u64::MAX, Lang::En), "16777216.00 TB");
    }

    #[test]
    fn the_slider_ends_are_the_systems_own_numbers() {
        let (min, max) = (446 * GIB + 12345, 932 * GIB + 777);
        assert_eq!(gb_range(min, max), (447, 932));
        assert_eq!(bytes_for(447, min, max), min, "the minimum is never under what Windows allows");
        assert_eq!(bytes_for(10, min, max), min);
        assert_eq!(bytes_for(932, min, max), max);
        assert_eq!(bytes_for(5000, min, max), max, "nor over its maximum");
        assert_eq!(bytes_for(600, min, max), 600 * GIB);
        // within one GB of each other: one value, the minimum
        assert_eq!(gb_range(10 * GIB + 1, 10 * GIB + 5), (11, 11));
        assert_eq!(bytes_for(11, 10 * GIB + 1, 10 * GIB + 5), 10 * GIB + 1);
    }
}
