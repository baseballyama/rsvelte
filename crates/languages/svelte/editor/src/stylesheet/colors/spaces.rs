//! Conversions between sRGB and the other color spaces, each step as the server's code takes it so
//! that the floating point results are the same.
#![expect(
    clippy::suboptimal_flops,
    clippy::imprecise_flops,
    clippy::manual_midpoint,
    clippy::float_cmp,
    clippy::while_float,
    clippy::many_single_char_names,
    reason = "each step is the server's, in its order and with its names, so that the floats match"
)]

use super::Color;

const RADIANS_TO_DEGREES: f64 = 360.0 / 2.0 / std::f64::consts::PI;
const DEGREES_TO_RADIANS: f64 = std::f64::consts::PI / 180.0;

/// JavaScript's `Math.round`, which rounds a half up.
pub(super) fn round(n: f64) -> f64 {
    let floor = n.floor();
    if n - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// JavaScript's `Number(n.toFixed(digits))`, which rounds a half away from zero by the exact value.
fn fixed(n: f64, digits: usize) -> f64 {
    let magnitude = n.abs();
    // Far past any digit a tie could end on, so a shorter expansion is exact.
    let exact = format!("{magnitude:.60}");
    let point = exact.find('.').unwrap_or(exact.len());
    let after = &exact[point + 1..];
    let tie = after.as_bytes().get(digits) == Some(&b'5')
        && after[digits + 1..].bytes().all(|c| c == b'0');
    let rounded: f64 = if tie {
        let step = 10f64.powi(-i32::try_from(digits).unwrap_or(i32::MAX));
        let shown = format!("{:.digits$}", magnitude + step / 2.0);
        shown.parse().unwrap_or(magnitude)
    } else {
        format!("{magnitude:.digits$}").parse().unwrap_or(magnitude)
    };
    if n < 0.0 { -rounded } else { rounded }
}

/// `n` rounded to two decimals as the server rounds Lab values.
fn hundredths(n: f64) -> f64 {
    round((n + f64::EPSILON) * 100.0) / 100.0
}

pub(super) fn from_hsl(hue: f64, saturation: f64, light: f64, alpha: f64) -> Color {
    let hue = hue / 60.0;
    if saturation == 0.0 {
        return Color {
            red: light,
            green: light,
            blue: light,
            alpha,
        };
    }
    let to_rgb = |t1: f64, t2: f64, mut hue: f64| {
        while hue < 0.0 {
            hue += 6.0;
        }
        while hue >= 6.0 {
            hue -= 6.0;
        }
        if hue < 1.0 {
            (t2 - t1) * hue + t1
        } else if hue < 3.0 {
            t2
        } else if hue < 4.0 {
            (t2 - t1) * (4.0 - hue) + t1
        } else {
            t1
        }
    };
    let t2 = if light <= 0.5 {
        light * (saturation + 1.0)
    } else {
        light + saturation - (light * saturation)
    };
    let t1 = light * 2.0 - t2;
    Color {
        red: to_rgb(t1, t2, hue + 2.0),
        green: to_rgb(t1, t2, hue),
        blue: to_rgb(t1, t2, hue - 2.0),
        alpha,
    }
}

/// Hue in whole degrees, saturation and lightness.
pub(super) fn hsl(color: Color) -> (f64, f64, f64) {
    let Color {
        red: r,
        green: g,
        blue: b,
        ..
    } = color;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (min + max) / 2.0;
    let chroma = max - min;
    if chroma <= 0.0 {
        return (0.0, 0.0, l);
    }
    let s = (if l <= 0.5 {
        chroma / (2.0 * l)
    } else {
        chroma / (2.0 - (2.0 * l))
    })
    .min(1.0);
    let h = if max == r {
        (g - b) / chroma + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    (round(h * 60.0), s, l)
}

pub(super) fn from_hwb(hue: f64, white: f64, black: f64, alpha: f64) -> Color {
    if white + black >= 1.0 {
        let gray = white / (white + black);
        return Color {
            red: gray,
            green: gray,
            blue: gray,
            alpha,
        };
    }
    let rgb = from_hsl(hue, 1.0, 0.5, alpha);
    let part = |c: f64| c * (1.0 - white - black) + white;
    Color {
        red: part(rgb.red),
        green: part(rgb.green),
        blue: part(rgb.blue),
        alpha,
    }
}

/// Hue, whiteness and blackness.
pub(super) fn hwb(color: Color) -> (f64, f64, f64) {
    let (h, ..) = hsl(color);
    let white = color.red.min(color.green).min(color.blue);
    let black = 1.0 - color.red.max(color.green).max(color.blue);
    (h, white, black)
}

/// sRGB from XYZ, each part rounded to a whole of 255 and kept from 0 to 255.
fn from_xyz([x, y, z]: [f64; 3], alpha: f64) -> Color {
    let (x, y, z) = (x / 100.0, y / 100.0, z / 100.0);
    let r = 3.240_625_477_320_053_3 * x - 1.537_207_972_210_318_7 * y - 0.498_628_598_698_247_9 * z;
    let g =
        -0.968_930_714_729_319_7 * x + 1.875_756_060_885_241_5 * y + 0.041_517_523_842_953_964 * z;
    let b =
        0.055_710_120_445_510_616 * x + -0.204_021_050_598_486_7 * y + 1.056_995_942_254_388_2 * z;
    let compand = |c: f64| {
        if c <= 0.003_130_8 {
            12.92 * c
        } else {
            (1.055 * c.powf(1.0 / 2.4) - 0.055).min(1.0)
        }
    };
    let part = |c: f64| {
        let c = round(compand(c) * 255.0);
        (if c >= 0.0 { c.min(255.0) } else { 0.0 }) / 255.0
    };
    Color {
        red: part(r),
        green: part(g),
        blue: part(b),
        alpha,
    }
}

fn to_xyz(color: Color) -> [f64; 3] {
    let linear = |c: f64| {
        let c = if c > 0.040_45 {
            ((c + 0.055) / 1.055).powf(2.4)
        } else {
            c / 12.92
        };
        c * 100.0
    };
    let (r, g, b) = (linear(color.red), linear(color.green), linear(color.blue));
    [
        r * 0.4124 + g * 0.3576 + b * 0.1805,
        r * 0.2126 + g * 0.7152 + b * 0.0722,
        r * 0.0193 + g * 0.1192 + b * 0.9505,
    ]
}

pub(super) fn from_lab(l: f64, a: f64, b: f64, alpha: f64) -> Color {
    let y = (l + 16.0) / 116.0;
    let x = (a / 500.0) + y;
    let z = y - (b / 200.0);
    let unbend = |c: f64| {
        let cube = c * c * c;
        if cube > 0.008_856 {
            cube
        } else {
            (c - 16.0 / 116.0) / 7.787
        }
    };
    from_xyz(
        [unbend(x) * 95.047, unbend(y) * 100.0, unbend(z) * 108.883],
        alpha,
    )
}

fn unrounded_lab(color: Color) -> [f64; 3] {
    let [x, y, z] = to_xyz(color);
    let bend = |c: f64| {
        if c > 0.008_856 {
            c.powf(1.0 / 3.0)
        } else {
            (7.787 * c) + (16.0 / 116.0)
        }
    };
    let (x, y, z) = (bend(x / 95.047), bend(y / 100.000), bend(z / 108.883));
    [(116.0 * y) - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// Lightness, a and b, each to two decimals.
pub(super) fn lab(color: Color) -> [f64; 3] {
    unrounded_lab(color).map(hundredths)
}

pub(super) fn from_lch(l: f64, c: f64, h: f64, alpha: f64) -> Color {
    let (a, b) = from_polar(c, h);
    from_lab(l, a, b, alpha)
}

/// Lightness, chroma and hue, each to two decimals.
pub(super) fn lch(color: Color) -> [f64; 3] {
    let [l, a, b] = unrounded_lab(color);
    let (c, h) = to_polar(a, b);
    [l, c, h].map(hundredths)
}

pub(super) fn from_oklab(l: f64, a: f64, b: f64, alpha: f64) -> Color {
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548 * b;
    let (l3, m3, s3) = (l_.powf(3.0), m_.powf(3.0), s_.powf(3.0));
    let x = 1.227_013_851_1 * l3 - 0.557_799_980_7 * m3 + 0.281_256_149 * s3;
    let y = -0.040_580_178_4 * l3 + 1.112_256_869_6 * m3 - 0.071_676_678_7 * s3;
    let z = -0.076_381_284_5 * l3 - 0.421_481_978_4 * m3 + 1.586_163_220_4 * s3;
    from_xyz([x * 100.0, y * 100.0, z * 100.0], alpha)
}

/// The lightness, a and b of `OKLab`.
fn unrounded_oklab(color: Color) -> [f64; 3] {
    let [x, y, z] = to_xyz(color).map(|c| c / 100.0);
    let l = 0.818_933_010_1 * x + 0.361_866_742_4 * y - 0.128_859_713_7 * z;
    let m = 0.032_984_543_6 * x + 0.929_311_871_5 * y + 0.036_145_638_7 * z;
    let s = 0.048_200_301_8 * x + 0.264_366_269_1 * y + 0.633_851_707 * z;
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    ]
}

/// The lightness of `OKLab` as a percentage, a and b, each to five decimals before the percentage.
pub(super) fn oklab(color: Color) -> [f64; 3] {
    let [l, a, b] = unrounded_oklab(color).map(|c| fixed(c, 5));
    [l * 100.0, a, b]
}

pub(super) fn from_oklch(l: f64, c: f64, h: f64, alpha: f64) -> Color {
    let (a, b) = from_polar(c, h);
    from_oklab(l, a, b, alpha)
}

/// OKLCH's lightness as a percentage and hue to three decimals, and chroma to five.
pub(super) fn oklch(color: Color) -> [f64; 3] {
    let [l, a, b] = unrounded_oklab(color);
    let (c, h) = to_polar(a, b);
    [fixed(l * 100.0, 3), fixed(c, 5), fixed(h, 3)]
}

fn from_polar(c: f64, h: f64) -> (f64, f64) {
    (
        c * (h * DEGREES_TO_RADIANS).cos(),
        c * (h * DEGREES_TO_RADIANS).sin(),
    )
}

/// Chroma and a hue from 0 to 360 degrees.
fn to_polar(a: f64, b: f64) -> (f64, f64) {
    let c = (a.powi(2) + b.powi(2)).sqrt();
    let mut h = b.atan2(a) * RADIANS_TO_DEGREES;
    while h < 0.0 {
        h += 360.0;
    }
    (c, h)
}
