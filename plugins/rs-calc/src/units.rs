//! The converter: what a unit is worth in the first one of its category, as an exact fraction. Data goes by 1024, as the design has it.
//! Temperatures have a formula. No currencies: their rates would need the internet.
use crate::num::{Err, Num};

/// `(symbol, numerator, denominator)`: one of it is `numerator / denominator` of the category's base.
type Unit = (&'static str, &'static str, &'static str);

pub struct Category {
    /// The name in the settings file.
    pub id: &'static str,
    pub units: &'static [Unit],
}

pub const CATEGORIES: [Category; 6] = [
    Category { id: "length", units: &[("m", "1", "1"), ("km", "1000", "1"), ("cm", "0.01", "1"), ("mm", "0.001", "1"), ("mi", "1609.344", "1"), ("ft", "0.3048", "1"), ("in", "0.0254", "1")] },
    Category { id: "mass", units: &[("kg", "1", "1"), ("g", "0.001", "1"), ("t", "1000", "1"), ("lb", "0.45359237", "1"), ("oz", "0.028349523125", "1")] },
    Category { id: "data", units: &[("B", "1", "1"), ("KB", "1024", "1"), ("MB", "1048576", "1"), ("GB", "1073741824", "1"), ("TB", "1099511627776", "1")] },
    // a knot is a nautical mile (1852 m) an hour
    Category { id: "speed", units: &[("m/s", "1", "1"), ("km/h", "10", "36"), ("mph", "0.44704", "1"), ("kn", "1852", "3600")] },
    Category { id: "area", units: &[("m²", "1", "1"), ("km²", "1000000", "1"), ("ha", "10000", "1"), ("ft²", "0.09290304", "1"), ("ac", "4046.8564224", "1")] },
    Category { id: "temp", units: &[("°C", "1", "1"), ("°F", "1", "1"), ("K", "1", "1")] },
];

/// The category of temperatures: the only one with values below zero.
pub const TEMP: usize = 5;

fn c(s: &str) -> Num {
    Num::parse(s).expect("a constant of this file")
}

/// `v` of unit `from` in unit `to`, both of category `cat`.
pub fn convert(v: Num, cat: usize, from: usize, to: usize) -> Result<Num, Err> {
    if cat == TEMP {
        let celsius = match from {
            0 => v,
            1 => v.sub(c("32")).mul(c("5")).div(c("9"))?,
            _ => v.sub(c("273.15")),
        };
        return match to {
            0 => celsius,
            1 => celsius.mul(c("1.8")).add(c("32")),
            _ => celsius.add(c("273.15")),
        }
        .check();
    }
    let (f, t) = (CATEGORIES[cat].units[from], CATEGORIES[cat].units[to]);
    v.mul(c(f.1)).mul(c(t.2)).div(c(f.2).mul(c(t.1)))?.check()
}

/// How many digits a converted value is shown with: 10 as the design has it, up to 15 when the whole part alone is longer.
pub fn digits(v: Num) -> usize {
    (v.e10() + 1).clamp(10, 15) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locale::{Loc, fmt};

    #[test]
    fn conversions_from_the_tables() {
        for (v, from, to, want) in [
            ("42.195", "km", "mi", "26.21875746"),
            ("1", "mi", "km", "1.609344"),
            ("12", "in", "ft", "1"),
            ("1", "ft", "cm", "30.48"),
            ("1", "lb", "g", "453.59237"),
            ("16", "oz", "lb", "1"),
            ("1", "t", "kg", "1000"),
            ("1.5", "GB", "MB", "1536"),
            ("1", "TB", "B", "1099511627776"),
            ("1", "B", "KB", "0.0009765625"),
            ("36", "km/h", "m/s", "10"),
            ("100", "km/h", "mph", "62.13711922"),
            ("1", "kn", "km/h", "1.852"),
            ("1", "ac", "ha", "0.40468564224"),
            ("1", "ac", "ft²", "43560"),
            ("1", "km²", "ha", "100"),
            ("-12", "°C", "°F", "10.4"),
            ("-40", "°F", "°C", "-40"),
            ("212", "°F", "°C", "100"),
            ("0", "°C", "K", "273.15"),
            ("0", "K", "°F", "-459.67"),
            ("100", "°C", "°C", "100"),
        ] {
            let at = |u: &str| CATEGORIES.iter().enumerate().find_map(|(i, c)| c.units.iter().position(|x| x.0 == u).map(|j| (i, j))).unwrap();
            let ((cat, f), (_, t)) = (at(from), at(to));
            let r = convert(Num::parse(v).unwrap(), cat, f, t).unwrap();
            assert_eq!(fmt(r, digits(r).max(want.len() - 1), &Loc::plain()).replace('−', "-"), want, "{v} {from} in {to}");
        }
    }
}
