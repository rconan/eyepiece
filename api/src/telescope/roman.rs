use std::fmt::Display;

use crate::Observer;

/// Nancy Grace Roman Space Telescope
///
/// 2.36m primary mirror seen through the Wide Field Instrument cold pupil mask:
/// 29.5% linear central obscuration and 6 secondary mirror support struts.
///
/// The struts do not point at the center of the pupil: they are arranged in 3 "V" pairs
/// with 6 different orientations, which gives the 12 diffraction spikes of the Roman PSF.
/// The geometry is fitted on the GalSim pupil mask `RST_WIM_Filter_skinny_SCA_1.fits`.
#[derive(Debug, Clone, Copy)]
pub struct Roman {
    diameter: f64,
    obscuration_radius: f64,
    /// struts: (direction [deg], signed offset of the strut axis from the center, width),
    /// offset and width in units of the pupil radius
    struts: [(f64, f64, f64); 6],
    /// pupil sampling [m]
    sampling: f64,
}
impl Roman {
    /// Creates a Roman Space Telescope object
    pub fn new() -> Self {
        Self {
            diameter: 2.36,
            obscuration_radius: 0.295 * 2.36 * 0.5,
            struts: [
                (18.17, -0.1903, 0.0655),
                (42.16, 0.1715, 0.0737),
                (137.40, -0.1644, 0.0650),
                (161.45, 0.1931, 0.0654),
                (257.62, -0.1841, 0.0667),
                (283.01, 0.1723, 0.0664),
            ],
            sampling: 1e-2,
        }
    }
    /// Sets the pupil sampling [m] (default: 1cm)
    ///
    /// The diffraction pattern of each star extends to ±λ/(2 sampling) around the star:
    /// a finer sampling gives longer diffraction spikes at the expense of computing time
    pub fn pupil_sampling(mut self, sampling: f64) -> Self {
        self.sampling = sampling;
        self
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
    /// Pupil sampling: the default 1cm resolves the ~8cm wide struts and extends the
    /// diffraction spikes to ±λ/(2x1cm) (±17" in H band) away from each star
    fn resolution(&self) -> f64 {
        self.sampling
    }
    fn inside_pupil(&self, x: f64, y: f64) -> bool {
        let r = x.hypot(y);
        if r > 0.5 * self.diameter || r < self.obscuration_radius {
            return false;
        }
        // off-axis spider struts
        let radius = 0.5 * self.diameter;
        for &(dir, offset, width) in &self.struts {
            let (s, c) = dir.to_radians().sin_cos();
            let along = x * c + y * s;
            let across = -x * s + y * c;
            if along > 0. && (across - offset * radius).abs() < 0.5 * width * radius {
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
            self.struts.len(),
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
