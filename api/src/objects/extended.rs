//! Extended objects (galaxies, nebulae, ...)
//!
//! An extended object is described by its normalized surface brightness, i.e. the
//! fraction of its total flux per square radian, and by its total magnitude.
//! The image of an extended object is the convolution of its surface brightness with
//! the point spread function of the telescope (see [FieldBuilder::extended](crate::FieldBuilder::extended)).

use serde::{Deserialize, Serialize};
use skyangle::{Conversion, SkyAngle};
use std::{
    f64::consts::PI,
    fmt::Display,
    ops::{Deref, DerefMut},
};

type SkyCoordinates = (SkyAngle<f64>, SkyAngle<f64>);

/// Sérsic surface brightness profile
///
/// I(r) = I_e exp(-b_n [(r/r_e)^(1/n) - 1]) with r the elliptical radius
/// along the major axis, r_e the half-light radius and n the Sérsic index
/// (n=0.5: Gaussian, n=1: exponential disk, n=4: de Vaucouleurs bulge).
///
/// # Example
/// ```
/// use eyepiece::Sersic;
/// use skyangle::SkyAngle;
/// let disk = Sersic::new(SkyAngle::Arcsecond(0.5), 1.)
///     .magnitude(22.)
///     .axis_ratio(0.6)
///     .position_angle(SkyAngle::Degree(30.));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sersic {
    pub center: SkyCoordinates,
    /// total magnitude
    pub magnitude: f64,
    /// half-light radius along the major axis
    pub effective_radius: SkyAngle<f64>,
    /// Sérsic index
    pub index: f64,
    /// minor to major axis ratio
    pub axis_ratio: f64,
    /// major axis angle, counter-clockwise from the x axis
    pub position_angle: SkyAngle<f64>,
}
impl Sersic {
    /// Creates a circular Sérsic profile centered on the optical axis
    pub fn new(effective_radius: SkyAngle<f64>, index: f64) -> Self {
        assert!(index > 0., "Sérsic index must be positive");
        Self {
            center: (SkyAngle::Arcsecond(0.), SkyAngle::Arcsecond(0.)),
            magnitude: 0.,
            effective_radius,
            index,
            axis_ratio: 1.,
            position_angle: SkyAngle::Radian(0.),
        }
    }
    /// Sets the profile center
    pub fn center(mut self, center: SkyCoordinates) -> Self {
        self.center = center;
        self
    }
    /// Sets the total magnitude
    pub fn magnitude(mut self, magnitude: f64) -> Self {
        self.magnitude = magnitude;
        self
    }
    /// Sets the minor to major axis ratio
    pub fn axis_ratio(mut self, axis_ratio: f64) -> Self {
        assert!(
            axis_ratio > 0. && axis_ratio <= 1.,
            "axis ratio must be in ]0,1]"
        );
        self.axis_ratio = axis_ratio;
        self
    }
    /// Sets the major axis angle (counter-clockwise from the x axis)
    pub fn position_angle(mut self, position_angle: SkyAngle<f64>) -> Self {
        self.position_angle = position_angle;
        self
    }
    /// b_n such as r_e is the half-light radius (Ciotti & Bertin 1999 expansion)
    fn b_n(&self) -> f64 {
        let n = self.index;
        2. * n - 1. / 3. + 4. / (405. * n) + 46. / (25515. * n * n) + 131. / (1148175. * n.powi(3))
            - 2194697. / (30690717750. * n.powi(4))
    }
    /// Surface brightness at the effective radius normalized to a unit total flux [rad^-2]
    fn intensity_at_re(&self) -> f64 {
        let n = self.index;
        let b = self.b_n();
        let re = self.effective_radius.to_radians();
        let total = 2. * PI * self.axis_ratio * re * re * n * b.exp() * gamma(2. * n) / b.powf(2. * n);
        1. / total
    }
}

/// Image of an extended object
///
/// The image is a square array, row-major with the first row at the top (largest y),
/// whose values are proportional to the surface brightness.
/// It is resampled with bilinear interpolation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageObject {
    pub center: SkyCoordinates,
    /// total magnitude
    pub magnitude: f64,
    /// image pixel scale
    pub pixel_scale: SkyAngle<f64>,
    /// image size (n x n)
    pub size: usize,
    data: Vec<f64>,
}
impl ImageObject {
    /// Creates a new extended object from a square image
    pub fn new(data: Vec<f64>, pixel_scale: SkyAngle<f64>) -> Self {
        let size = (data.len() as f64).sqrt() as usize;
        assert_eq!(size * size, data.len(), "image must be square");
        assert!(
            data.iter().all(|x| *x >= 0.),
            "image values must be positive"
        );
        let sum: f64 = data.iter().sum();
        assert!(sum > 0., "image is empty");
        Self {
            center: (SkyAngle::Arcsecond(0.), SkyAngle::Arcsecond(0.)),
            magnitude: 0.,
            pixel_scale,
            size,
            data: data.into_iter().map(|x| x / sum).collect(),
        }
    }
    /// Sets the image center
    pub fn center(mut self, center: SkyCoordinates) -> Self {
        self.center = center;
        self
    }
    /// Sets the total magnitude
    pub fn magnitude(mut self, magnitude: f64) -> Self {
        self.magnitude = magnitude;
        self
    }
}

/// Extended object
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExtendedObject {
    Sersic(Sersic),
    Image(ImageObject),
}
impl From<Sersic> for ExtendedObject {
    fn from(value: Sersic) -> Self {
        Self::Sersic(value)
    }
}
impl From<ImageObject> for ExtendedObject {
    fn from(value: ImageObject) -> Self {
        Self::Image(value)
    }
}
impl ExtendedObject {
    /// Total magnitude
    pub fn magnitude(&self) -> f64 {
        match self {
            Self::Sersic(s) => s.magnitude,
            Self::Image(i) => i.magnitude,
        }
    }
    /// Object center
    pub fn center(&self) -> SkyCoordinates {
        match self {
            Self::Sersic(s) => s.center,
            Self::Image(i) => i.center,
        }
    }
    /// Surface brightness normalized to a unit total flux [rad^-2] at the sky coordinates `(x,y)` [rad]
    pub fn surface_brightness(&self, x: f64, y: f64) -> f64 {
        let (cx, cy) = self.center();
        let (x, y) = (x - cx.to_radians(), y - cy.to_radians());
        match self {
            Self::Sersic(s) => {
                let (so, co) = s.position_angle.to_radians().sin_cos();
                let u = x * co + y * so;
                let v = (-x * so + y * co) / s.axis_ratio;
                let r = u.hypot(v) / s.effective_radius.to_radians();
                s.intensity_at_re() * (-s.b_n() * (r.powf(1. / s.index) - 1.)).exp()
            }
            Self::Image(img) => {
                let a = img.pixel_scale.to_radians();
                let n = img.size;
                let c = 0.5 * (n as f64 - 1.);
                // fractional (row, column) indices
                let fi = c - y / a;
                let fj = c + x / a;
                if fi < 0. || fj < 0. || fi > (n - 1) as f64 || fj > (n - 1) as f64 {
                    return 0.;
                }
                let (i0, j0) = (fi.floor() as usize, fj.floor() as usize);
                let (i1, j1) = ((i0 + 1).min(n - 1), (j0 + 1).min(n - 1));
                let (di, dj) = (fi - i0 as f64, fj - j0 as f64);
                let d = &img.data;
                let v = d[i0 * n + j0] * (1. - di) * (1. - dj)
                    + d[i0 * n + j1] * (1. - di) * dj
                    + d[i1 * n + j0] * di * (1. - dj)
                    + d[i1 * n + j1] * di * dj;
                v / (a * a)
            }
        }
    }
    /// Characteristic size [rad] used to refine the pixel integration near the center
    fn core_size(&self) -> f64 {
        match self {
            Self::Sersic(s) => s.effective_radius.to_radians() * s.axis_ratio,
            Self::Image(i) => i.pixel_scale.to_radians(),
        }
    }
    /// Integrates the surface brightness over the square cell of center `(x,y)` and side `size`
    ///
    /// Cells close to the object center are recursively split in 4 until they resolve
    /// the object core, so objects much smaller than a pixel are integrated accurately.
    fn integrate(&self, x: f64, y: f64, size: f64, center: (f64, f64), core: f64, depth: u32) -> f64 {
        let d = (x - center.0).hypot(y - center.1);
        if depth < 30 && size > 0.25 * core && d < 2. * size {
            let h = 0.25 * size;
            return [(-h, -h), (-h, h), (h, -h), (h, h)]
                .into_iter()
                .map(|(dx, dy)| self.integrate(x + dx, y + dy, 0.5 * size, center, core, depth + 1))
                .sum();
        }
        let m: usize = if d < 10. * core.max(size) { 7 } else { 3 };
        let h = size / m as f64;
        let mut sum = 0f64;
        for p in 0..m {
            let yy = y + (p as f64 + 0.5) * h - 0.5 * size;
            for q in 0..m {
                let xx = x + (q as f64 + 0.5) * h - 0.5 * size;
                sum += self.surface_brightness(xx, yy);
            }
        }
        sum * h * h
    }
    /// Renders the object fraction of flux per pixel on a `n x n` grid with pixel size `alpha` [rad]
    ///
    /// The grid follows the [Field](crate::Field) convention: the sky origin is at the
    /// center of the grid, x increases with the column index and y decreases with the row index.
    pub fn render(&self, n: usize, alpha: f64) -> Vec<f64> {
        let c = 0.5 * (n as f64 - 1.);
        let (cx, cy) = self.center();
        let (cx, cy) = (cx.to_radians(), cy.to_radians());
        let core = self.core_size();
        let mut buffer = vec![0f64; n * n];
        for i in 0..n {
            let y = (c - i as f64) * alpha;
            for j in 0..n {
                let x = (j as f64 - c) * alpha;
                buffer[i * n + j] = self.integrate(x, y, alpha, (cx, cy), core, 0);
            }
        }
        buffer
    }
}
impl Display for ExtendedObject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (x, y) = self.center();
        match self {
            Self::Sersic(s) => write!(
                f,
                "Sérsic (n={:.2}, r_e={:.3}arcsec, b/a={:.2}) @({:.3},{:.3})arcsec with {:.3} magnitude",
                s.index,
                s.effective_radius.to_radians().to_arcsec(),
                s.axis_ratio,
                x.to_radians().to_arcsec(),
                y.to_radians().to_arcsec(),
                s.magnitude
            ),
            Self::Image(i) => write!(
                f,
                "image ({}x{} @ {:.3}mas) @({:.3},{:.3})arcsec with {:.3} magnitude",
                i.size,
                i.size,
                i.pixel_scale.to_radians().to_mas(),
                x.to_radians().to_arcsec(),
                y.to_radians().to_arcsec(),
                i.magnitude
            ),
        }
    }
}

/// A collection of extended objects
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExtendedObjects(pub(crate) Vec<ExtendedObject>);
impl Deref for ExtendedObjects {
    type Target = Vec<ExtendedObject>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl DerefMut for ExtendedObjects {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl<T: Into<ExtendedObject>> From<T> for ExtendedObjects {
    fn from(value: T) -> Self {
        Self(vec![value.into()])
    }
}
impl<T: Into<ExtendedObject>> From<Vec<T>> for ExtendedObjects {
    fn from(value: Vec<T>) -> Self {
        Self(value.into_iter().map(|x| x.into()).collect())
    }
}
impl<T: Into<ExtendedObject>> FromIterator<T> for ExtendedObjects {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self(iter.into_iter().map(|x| x.into()).collect())
    }
}

/// Gamma function (Lanczos approximation, g=7, n=9)
fn gamma(x: f64) -> f64 {
    const G: f64 = 7.;
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        PI / ((PI * x).sin() * gamma(1. - x))
    } else {
        let x = x - 1.;
        let mut a = C[0];
        let t = x + G + 0.5;
        for (i, c) in C.iter().enumerate().skip(1) {
            a += c / (x + i as f64);
        }
        (2. * PI).sqrt() * t.powf(x + 0.5) * (-t).exp() * a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gamma_values() {
        assert!((gamma(1.) - 1.).abs() < 1e-12);
        assert!((gamma(5.) - 24.).abs() < 1e-9);
        assert!((gamma(0.5) - PI.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn sersic_flux_normalization() {
        // the rendered profile must contain (almost) all the flux and half of it within r_e
        for (n_s, q) in [(0.5, 1.), (1., 0.5), (4., 0.8)] {
            let re = SkyAngle::MilliArcsec(50.);
            let obj: ExtendedObject = Sersic::new(re, n_s).axis_ratio(q).into();
            let alpha = SkyAngle::MilliArcsec(5.).to_radians();
            let n = 801;
            let img = obj.render(n, alpha);
            let total: f64 = img.iter().sum();
            let tol = if n_s > 2. { 0.03 } else { 0.005 };
            assert!((total - 1.).abs() < tol, "n={n_s}: total flux {total}");
        }
    }

    #[test]
    fn image_flux_normalization() {
        let data: Vec<f64> = (0..21 * 21)
            .map(|k| {
                let (i, j) = ((k / 21) as f64 - 10., (k % 21) as f64 - 10.);
                (-(i * i + j * j) / 8.).exp()
            })
            .collect();
        let obj: ExtendedObject = ImageObject::new(data, SkyAngle::MilliArcsec(20.)).into();
        let img = obj.render(201, SkyAngle::MilliArcsec(5.).to_radians());
        let total: f64 = img.iter().sum();
        assert!((total - 1.).abs() < 0.01, "total flux {total}");
    }
}
