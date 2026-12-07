use std::fmt::Display;

use crate::Observer;

/// Nancy Grace Roman Space Telescope
///
/// 2.36m primary mirror with a 30.3% linear central obscuration and 6 secondary mirror support struts
#[derive(Debug, Clone, Copy)]
pub struct Roman {
    diameter: f64,
    obscuration_radius: f64,
    strut_width: f64,
    n_strut: usize,
}
impl Roman {
    /// Creates a Roman Space Telescope object
    pub fn new() -> Self {
        Self {
            diameter: 2.36,
            obscuration_radius: 0.303 * 2.36 * 0.5,
            strut_width: 0.05,
            n_strut: 6,
        }
    }
    /// Roman Wide Field Instrument pixel scale [arcsec]
    pub const WFI_PIXEL_SCALE: f64 = 0.11;
}
impl Default for Roman {
    fn default() -> Self {
        Self::new()
    }
}
impl Observer for Roman {
    fn diameter(&self) -> f64 {
        self.diameter
    }
    fn inside_pupil(&self, x: f64, y: f64) -> bool {
        let r = x.hypot(y);
        if r > 0.5 * self.diameter || r < self.obscuration_radius {
            return false;
        }
        // radial spider struts, every 60deg starting at 30deg
        for k in 0..self.n_strut {
            let o = std::f64::consts::PI * (2. * k as f64 / self.n_strut as f64 + 1. / 6.);
            let (s, c) = o.sin_cos();
            let along = x * c + y * s;
            let across = -x * s + y * c;
            if along > 0. && across.abs() < 0.5 * self.strut_width {
                return false;
            }
        }
        true
    }
}
impl Display for Roman {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Roman: {}m diameter ({:.3}m diameter obscuration, {} struts), {:.3}m^2 collection area",
            self.diameter,
            2. * self.obscuration_radius,
            self.n_strut,
            self.area()
        )
    }
}

use serde::ser::{Serialize, Serializer};
impl Serialize for Roman {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        "Roman".serialize(serializer)
    }
}
