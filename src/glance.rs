//! How the game goes, short enough for the icon beside the clock.

use crate::{
    analysis::{Segment, ms, times},
    i18n::tr,
    verdict::Quality,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    /// No game is open, or nothing is known yet.
    Off,
    Good,
    Slow,
    Bad,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glance {
    pub light: Light,
    pub text: String,
}

/// What netlane knows about the game that is open.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub game: String,
    /// Typical ping. `None` until enough answers came.
    pub ping: Option<f64>,
    /// How often it lagged in the last minute, by the place that caused it.
    pub lagged: [usize; 3],
    /// Temperature of the graphics card if it is too hot.
    pub hot: Option<f64>,
}

/// As many as it takes for a message, see `alerts`.
pub const LAGS_A_LOT: usize = 3;

pub fn glance(seen: Option<&Seen>) -> Glance {
    let of = |light, text| Glance { light, text };
    let Some(seen) = seen else {
        return of(Light::Off, tr("Netlane is waiting for your game").into());
    };
    let game = &seen.game;
    let count: usize = seen.lagged.iter().sum();
    if count > 0 {
        let light = if count >= LAGS_A_LOT {
            Light::Bad
        } else {
            Light::Slow
        };
        let place = Segment::ALL
            .into_iter()
            // The nearest place wins a tie, because the player can do most about it.
            .rev()
            .max_by_key(|&segment| seen.lagged[segment as usize]);
        let place = match place {
            Some(Segment::Lan) => tr("your home network"),
            Some(Segment::Isp) => tr("your internet"),
            Some(Segment::Remote) | None => tr("the game server or the route to it"),
        };
        let text = tr!(
            "{game}: lagged {times} in the last minute, because of {place}",
            game = game,
            times = times(count),
            place = place
        );
        return of(light, text);
    }
    if let Some(degrees) = seen.hot {
        let text = tr!(
            "{game}: your graphics card is hot, {degrees} °C",
            game = game,
            degrees = format!("{degrees:.0}")
        );
        return of(Light::Slow, text);
    }
    let Some(ping) = seen.ping else {
        return of(
            Light::Off,
            tr!("{game}: checking your connection...", game = game),
        );
    };
    let (light, word) = match Quality::of(ping) {
        Quality::Good => (Light::Good, tr("all good")),
        Quality::Slow => (Light::Slow, tr("a bit slow")),
        Quality::Bad => (Light::Bad, tr("very slow")),
    };
    of(light, format!("{game}: {}, {word}", ms(ping)))
}

/// The icon of netlane in 64 x 64 pixels.
const ICON: &[u8] = include_bytes!("../assets/icon.rgba");
const ICON_SIZE: usize = 64;

/// The icon with the sign for `light` in a corner, as RGBA. Each light has its own shape, for
/// players who cannot tell the colours apart.
pub fn picture(size: usize, light: Light) -> Vec<u8> {
    /// Points looked at per pixel and direction, which makes smooth edges.
    const FINE: usize = 4;
    let mut pixels = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0.0_f32; 4];
            for step in 0..FINE * FINE {
                let at = |pixel: usize, part: usize| {
                    (pixel as f32 + (part as f32 + 0.5) / FINE as f32) / size as f32
                };
                let (x, y) = (at(x, step % FINE), at(y, step / FINE));
                let [r, g, b, a] = sign(light, x, y).unwrap_or_else(|| icon(x, y));
                // Transparent points must not darken the edge.
                let alpha = f32::from(a);
                sum[0] += f32::from(r) * alpha;
                sum[1] += f32::from(g) * alpha;
                sum[2] += f32::from(b) * alpha;
                sum[3] += alpha;
            }
            let alpha = sum[3].max(1.0);
            let all = (FINE * FINE) as f32;
            pixels.extend([
                (sum[0] / alpha) as u8,
                (sum[1] / alpha) as u8,
                (sum[2] / alpha) as u8,
                (sum[3] / all) as u8,
            ]);
        }
    }
    pixels
}

/// `x` and `y` are between 0 and 1.
fn icon(x: f32, y: f32) -> [u8; 4] {
    let at = |part: f32| ((part * ICON_SIZE as f32) as usize).min(ICON_SIZE - 1);
    let start = (at(y) * ICON_SIZE + at(x)) * 4;
    ICON.get(start..start + 4)
        .and_then(|pixel| pixel.try_into().ok())
        .unwrap_or_default()
}

fn sign(light: Light, x: f32, y: f32) -> Option<[u8; 4]> {
    const MIDDLE: f32 = 0.69;
    const RADIUS: f32 = 0.27;
    /// Keeps the sign apart from the icon.
    const EDGE: f32 = 0.07;
    let (x, y) = (x - MIDDLE, y - MIDDLE);
    let inside = |grown: f32| match light {
        Light::Off => false,
        Light::Good => x.hypot(y) <= RADIUS + grown,
        Light::Slow => {
            let (top, bottom) = (-RADIUS - grown * 1.6, RADIUS + grown);
            let width = (y - top) / (bottom - top) * (RADIUS + 0.04 + grown * 1.4);
            (top..=bottom).contains(&y) && x.abs() <= width
        }
        Light::Bad => x.abs().max(y.abs()) <= RADIUS * 0.9 + grown,
    };
    let [r, g, b] = match light {
        Light::Off | Light::Good => [0x5f, 0xc4, 0x8f],
        Light::Slow => [0xf0, 0xcf, 0x5a],
        Light::Bad => [0xff, 0x55, 0x45],
    };
    if inside(0.0) {
        Some([r, g, b, 255])
    } else if inside(EDGE) {
        Some([0x12, 0x21, 0x2a, 255])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(ping: Option<f64>, lagged: [usize; 3], hot: Option<f64>) -> Seen {
        Seen {
            game: "Game".into(),
            ping,
            lagged,
            hot,
        }
    }

    #[test]
    fn says_the_most_important_thing() {
        let look = |seen: Seen| {
            let glance = glance(Some(&seen));
            (glance.light, glance.text)
        };
        assert_eq!(
            look(seen(Some(3.0), [0; 3], None)),
            (Light::Good, "Game: 3 ms, all good".into())
        );
        assert_eq!(look(seen(Some(90.0), [0; 3], None)).0, Light::Slow);
        assert_eq!(look(seen(Some(200.0), [0; 3], None)).0, Light::Bad);
        assert_eq!(look(seen(None, [0; 3], None)).0, Light::Off);
        let (light, text) = look(seen(Some(3.0), [0, 1, 0], Some(99.0)));
        assert!(light == Light::Slow && text.contains("1 time") && text.contains("your internet"));
        let (light, text) = look(seen(Some(3.0), [2, 2, 0], None));
        assert!(light == Light::Bad && text.contains("your home"), "{text}");
        let (light, text) = look(seen(Some(3.0), [0; 3], Some(99.0)));
        assert!(light == Light::Slow && text.contains("99 °C"), "{text}");
        assert_eq!(glance(None).light, Light::Off);
    }

    #[test]
    fn every_light_has_its_own_shape() {
        // Solid pixels of the sign, whatever their colour.
        let shape = |light| -> Vec<bool> {
            let plain = picture(32, Light::Off);
            let signed = picture(32, light);
            plain
                .chunks(4)
                .zip(signed.chunks(4))
                .map(|(a, b)| a != b)
                .collect()
        };
        let [good, slow, bad] = [Light::Good, Light::Slow, Light::Bad].map(shape);
        assert!(good.iter().any(|&changed| changed));
        let differs = |a: &[bool], b: &[bool]| a.iter().zip(b).filter(|(a, b)| a != b).count();
        for (a, b) in [(&good, &slow), (&good, &bad), (&slow, &bad)] {
            assert!(differs(a, b) > 20, "{}", differs(a, b));
        }
    }

    #[test]
    fn pictures_have_the_asked_size() {
        for size in [16, 20, 24, 32] {
            assert_eq!(picture(size, Light::Bad).len(), size * size * 4);
        }
    }
}
