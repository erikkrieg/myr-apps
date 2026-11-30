use crate::Rgb;

pub fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}
pub fn parse(value: &str) -> Result<Rgb, &'static str> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Use #RRGGBB, #RGB or rgb(0, 128, 255)");
        }
        return match hex.len() {
            6 => Ok([
                u8::from_str_radix(&hex[0..2], 16).unwrap(),
                u8::from_str_radix(&hex[2..4], 16).unwrap(),
                u8::from_str_radix(&hex[4..6], 16).unwrap(),
            ]),
            3 => {
                let mut rgb = [0; 3];
                for (i, ch) in hex.chars().enumerate() {
                    rgb[i] = ch.to_digit(16).unwrap() as u8 * 17;
                }
                Ok(rgb)
            }
            _ => Err("Hex colors need 3 or 6 digits"),
        };
    }
    let body = value
        .strip_prefix("rgb(")
        .and_then(|v| v.strip_suffix(')'))
        .unwrap_or(value);
    let channels = body
        .split(',')
        .map(|c| c.trim().parse::<u8>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "RGB channels must be integers from 0 to 255")?;
    channels
        .try_into()
        .map_err(|_| "Use three RGB channels, for example rgb(0, 128, 255)")
}
#[derive(Clone, Copy, Debug)]
pub struct Hsv {
    pub hue: f64,
    pub saturation: f64,
    pub value: f64,
}
impl Hsv {
    pub fn from_rgb(rgb: Rgb) -> Self {
        let [r, g, b] = rgb.map(|c| f64::from(c) / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;
        let hue = if delta == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / delta).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };
        Self {
            hue,
            saturation: if max == 0.0 { 0.0 } else { delta / max },
            value: max,
        }
    }
    pub fn rgb(self) -> Rgb {
        let h = self.hue.rem_euclid(360.0) / 60.0;
        let v = self.value.clamp(0.0, 1.0);
        let c = v * self.saturation.clamp(0.0, 1.0);
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let m = v - c;
        let rgb = match h as u8 {
            0 => [c, x, 0.0],
            1 => [x, c, 0.0],
            2 => [0.0, c, x],
            3 => [0.0, x, c],
            4 => [x, 0.0, c],
            _ => [c, 0.0, x],
        };
        rgb.map(|n| ((n + m) * 255.0).round() as u8)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_rgb_hex_and_reject_invalid_values() {
        for value in ["#08f", "#0088FF", "rgb(0, 136, 255)", "0,136,255"] {
            assert_eq!(parse(value), Ok([0, 136, 255]));
        }
        for value in [
            "#zzffff",
            "#éfffff",
            "#ff",
            "256,0,0",
            "-1,0,0",
            "1,2",
            "rgb(1,2,3",
            "1.5,2,3",
        ] {
            assert!(parse(value).is_err(), "{value}");
        }
        assert_eq!(hex([0, 136, 255]), "#0088ff");
    }
    #[test]
    fn hsv_reference_colors_and_roundtrip() {
        for (h, rgb) in [
            (0., [255, 0, 0]),
            (60., [255, 255, 0]),
            (120., [0, 255, 0]),
            (180., [0, 255, 255]),
            (240., [0, 0, 255]),
            (300., [255, 0, 255]),
        ] {
            assert_eq!(
                Hsv {
                    hue: h,
                    saturation: 1.,
                    value: 1.
                }
                .rgb(),
                rgb
            );
        }
        for rgb in [
            [0, 0, 0],
            [255, 255, 255],
            [12, 24, 128],
            [0, 136, 255],
            [238, 100, 100],
        ] {
            assert_eq!(Hsv::from_rgb(rgb).rgb(), rgb);
        }
        assert_eq!(
            Hsv {
                hue: 123.,
                saturation: 0.,
                value: 0.5
            }
            .rgb(),
            [128, 128, 128]
        );
    }
}
