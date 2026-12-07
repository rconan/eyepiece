use std::path::Path;

use image::{ImageResult, Rgb, RgbImage};

use crate::{
    Field, Intensity, Observer, Observing, ObservingModes, PixelScale, SaveOptions, Star, ZpDft,
};
use num_complex::Complex;
use rand_distr::{Distribution, Poisson};

pub fn shift_and_add(buffer: &mut [f64], x0: f64, y0: f64, n: i32, intensity: Vec<f64>) {
    let i0 = x0 as i32;
    let j0 = y0 as i32;
    for i in 0..n {
        let ii = i0 + i;
        if ii < 0 || ii >= n {
            continue;
        }
        for j in 0..n {
            let jj = j0 + j;
            if jj < 0 || jj >= n {
                continue;
            }
            let k = i * n + j;
            let kk = ii * n + jj;
            buffer[kk as usize] += intensity[k as usize];
        }
    }
}

pub fn binning(intensity_sampling: usize, m: usize, buffer: Vec<f64>) -> Vec<f64> {
    let n = intensity_sampling / m;
    let n_buffer = n * m;
    let h = (intensity_sampling - n_buffer) / 2;
    let mut image = vec![0f64; n * n];
    let rows: Vec<_> = buffer
        .chunks(intensity_sampling)
        .flat_map(|r| r.iter().skip(h).take(n_buffer))
        .collect();
    let matched_buffer: Vec<_> = (0..n_buffer)
        .flat_map(|k| {
            rows.iter()
                .skip(k + h * n_buffer)
                .step_by(n_buffer)
                .take(n_buffer)
                .collect::<Vec<_>>()
        })
        .collect();
    for i in 0..n {
        let ii = i * m;
        for j in 0..n {
            let jj = j * m;
            let mut bin = 0f64;
            for ib in 0..m {
                for jb in 0..m {
                    let kk = (ii + ib) * n_buffer + jj + jb;
                    bin += **matched_buffer[kk];
                }
            }
            let k = i + j * n;
            image[k] = bin;
        }
    }
    image
}

impl<T, M> Field<T, M>
where
    T: Observer,
    M: ObservingModes,
    Observing<M>: Intensity,
{
    /// Adds the image of the extended objects to the intensity `buffer`
    ///
    /// The extended objects surface brightness is rendered on the `n x n` intensity grid
    /// with pixel size `alpha` [rad] and convolved with the on-axis point spread function.
    pub(super) fn add_extended(&mut self, buffer: &mut [f64], n: usize, n_dft: usize, alpha: f64) {
        if self.extended.is_empty() {
            return;
        }
        log::info!("computing the image of {} extended objects", self.extended.len());
        let area = self.observer.area();
        // surface brightness model in photons per pixel
        let mut model = vec![0f64; n * n];
        for obj in self.extended.iter() {
            let n_photon = self.photometry.n_photon(obj.magnitude()) * self.exposure * area;
            model
                .iter_mut()
                .zip(obj.render(n, alpha))
                .for_each(|(m, o)| *m += o * n_photon);
        }
        // on-axis PSF, peak at (n/2,n/2), normalized to a unit total flux
        self.observing_mode
            .init_fft(n_dft, self.observer.resolution());
        let pupil = self.observer.pupil(None);
        let psf_norm = self.observer.resolution().powi(2) / area;
        let psf: Vec<f64> = self
            .observing_mode
            .intensity(pupil, n, &Star::default())
            .unwrap()
            .into_iter()
            .map(|x| x * psf_norm)
            .collect();
        // FFT convolution, zero-padded to avoid wrap-around
        let n_fft = 2 * n;
        let to_cpx = |x: Vec<f64>| -> Vec<Complex<f64>> {
            x.into_iter().map(|x| Complex::new(x, 0.)).collect()
        };
        let model_sum: f64 = model.iter().sum();
        let psf_sum: f64 = psf.iter().sum();
        let mut fft = ZpDft::forward(n_fft);
        let model_spectrum = fft.reset().zero_padding(to_cpx(model)).process().buffer();
        let psf_spectrum = fft.reset().zero_padding(to_cpx(psf)).process().buffer();
        let product: Vec<Complex<f64>> = model_spectrum
            .iter()
            .zip(&psf_spectrum)
            .map(|(m, p)| m * p)
            .collect();
        let mut ifft = ZpDft::inverse(n_fft);
        ifft.zero_padding(product).process();
        // circular convolution preserves the total flux: sets the FFT normalization
        let scale = model_sum * psf_sum / ifft.real().iter().sum::<f64>();
        let mut image: Vec<f64> = ifft
            .shift()
            .crop(n)
            .real()
            .into_iter()
            .map(|x| (x * scale).max(0.))
            .collect();
        if self.poisson_noise {
            let mut rng = rand::thread_rng();
            image.iter_mut().filter(|i| **i > 0.).for_each(|i| {
                *i = Poisson::new(*i).unwrap().sample(&mut rng);
            });
        }
        buffer
            .iter_mut()
            .zip(image)
            .for_each(|(b, i)| *b += i);
    }
}

#[cfg(feature = "parallel")]
mod parallel;
#[cfg(not(feature = "parallel"))]
mod serial;

#[derive(Debug, Clone, Default)]
pub struct FieldImage {
    #[allow(dead_code)]
    pixel_scale: PixelScale,
    resolution: (usize, usize),
    pixels: Vec<f64>,
}
impl<T, M> From<Field<T, M>> for FieldImage
where
    T: Observer,
    M: ObservingModes + Send,
    Observing<M>: Intensity,
{
    fn from(mut field: Field<T, M>) -> Self {
        let pixels = field.intensity(None);
        let n = field.intensity_sampling.unwrap();
        FieldImage {
            pixel_scale: field.pixel_scale,
            resolution: (n, n),
            pixels,
        }
    }
}
impl FieldImage {
    pub fn masked(&mut self, mask: &impl Observer) -> &mut Self {
        let (n, m) = self.resolution;
        for i in 0..n {
            let y = i as f64 - 0.5 * (n - 1) as f64;
            for j in 0..m {
                let x = j as f64 - 0.5 * (m - 1) as f64;
                if !mask.inside_pupil(x, y) {
                    self.pixels[i * m + j] = 0f64;
                }
            }
        }
        self
    }
    pub fn resolution(&self) -> [usize; 2] {
        [self.resolution.0, self.resolution.1]
    }
    pub fn flux(&self) -> f64 {
        self.pixels.iter().sum()
    }
    pub fn save<P: AsRef<Path>>(&self, path: P, save_options: SaveOptions) -> ImageResult<()> {
        let mut intensity = self.pixels.clone();
        match path.as_ref().extension().and_then(|p| p.to_str()) {
            Some("png" | "jpg" | "tiff") => {
                if let Some(lufn) = save_options.lufn {
                    intensity.iter_mut().for_each(|i| *i = lufn(*i));
                }

                let threshold = save_options.saturation.threshold(intensity.iter());
                intensity.iter_mut().for_each(|i| *i /= threshold);

                let lut = colorous::CUBEHELIX;
                let n_px = (intensity.len() as f64).sqrt() as usize;
                let mut img = RgbImage::new(n_px as u32, n_px as u32);
                img.pixels_mut().zip(&intensity).for_each(|(p, i)| {
                    *p = Rgb(lut.eval_continuous(*i).into_array());
                });
                img.save(path.as_ref()).expect(&format!(
                    "failed to write field intensity into image {:?}",
                    path.as_ref()
                ))
            }
            _ => unimplemented!(),
        };
        Ok(())
    }
    pub fn pixels(&self) -> Vec<u8> {
        let mut intensity = self.pixels.clone();

        dbg!(intensity.iter().sum::<f64>());
        dbg!(intensity.iter().max_by(|x, y| x.partial_cmp(y).unwrap()));

        let save_options = SaveOptions::default();
        let threshold = save_options.saturation.threshold(intensity.iter());
        intensity.iter_mut().for_each(|i| *i /= threshold);

        let lut = colorous::CUBEHELIX;
        intensity
            .iter()
            .flat_map(|i| lut.eval_continuous(*i).into_array().to_vec())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::{Builder, Field, FieldBuilder, Gmt, Hst, PixelScale, Sersic, Star};
    use skyangle::SkyAngle;

    /// A Sérsic profile much smaller than the diffraction limit must image like a star
    fn point_like<T: crate::Observer + std::fmt::Display>(tel: T, n: usize) {
        let mag = 10.;
        let mut star: Field<T> = FieldBuilder::new(tel.clone())
            .pixel_scale(PixelScale::NyquistFraction(2))
            .field_of_view(n)
            .photometry("H")
            .build();
        // on even grids the origin is a pixel corner: moves the source to a pixel center
        // (on a corner, the pixel-integrated galaxy is slightly blurred w.r.t. the star)
        let h = if n % 2 == 0 { 0.5 * star.resolution() } else { 0. };
        let xy = (SkyAngle::Radian(h), SkyAngle::Radian(h));
        star.objects = Star::new(xy).magnitude(mag).into();
        let star_img = star.intensity(None);
        let galaxy = Sersic::new(SkyAngle::MilliArcsec(0.005), 1.)
            .magnitude(mag)
            .center(xy);
        let mut gal: Field<T> = FieldBuilder::new(tel)
            .pixel_scale(PixelScale::NyquistFraction(2))
            .field_of_view(n)
            .photometry("H")
            .objects(vec![])
            .extended(galaxy)
            .build();
        let gal_img = gal.intensity(None);
        let (s, g): (f64, f64) = (star_img.iter().sum(), gal_img.iter().sum());
        let peak = star_img.iter().cloned().fold(0., f64::max);
        let max_diff = star_img
            .iter()
            .zip(&gal_img)
            .map(|(a, b)| (a - b).abs())
            .fold(0., f64::max);
        let centroid = |img: &[f64]| -> (f64, f64) {
            let (mut cx, mut cy, mut t) = (0., 0., 0.);
            for (k, v) in img.iter().enumerate() {
                cx += (k % n) as f64 * v;
                cy += (k / n) as f64 * v;
                t += v;
            }
            (cx / t, cy / t)
        };
        let (cs, cg) = (centroid(&star_img), centroid(&gal_img));
        assert!((cs.0 - cg.0).abs() < 1e-2 && (cs.1 - cg.1).abs() < 1e-2, "{cs:?} vs {cg:?}");
        println!("flux star {s:.4e}, galaxy {g:.4e}; max diff / peak {:.2e}", max_diff / peak);
        assert!((s - g).abs() / s < 1e-3);
        assert!(max_diff / peak < 1e-2);
    }

    /// Stars at sub-pixel positions must land where requested
    /// (x along increasing columns, y along decreasing rows)
    #[test]
    fn star_subpixel_position() {
        for n in [64usize, 65] {
            for f in [0.3, 0.5, 0.7, 1.0, -0.4] {
                let field: Field<Hst> = FieldBuilder::new(Hst::new())
                    .pixel_scale(PixelScale::NyquistFraction(2))
                    .field_of_view(n)
                    .build();
                let a = field.resolution();
                let mut field: Field<Hst> = FieldBuilder::new(Hst::new())
                    .pixel_scale(PixelScale::NyquistFraction(2))
                    .field_of_view(n)
                    .objects(Star::new((SkyAngle::Radian(f * a), SkyAngle::Radian(-2. * f * a))))
                    .build();
                let img = field.intensity(None);
                let (mut cx, mut cy, mut t) = (0., 0., 0.);
                for (k, v) in img.iter().enumerate() {
                    cx += (k % n) as f64 * v;
                    cy += (k / n) as f64 * v;
                    t += v;
                }
                let c = 0.5 * (n as f64 - 1.);
                let (col, row) = (cx / t - c, cy / t - c);
                assert!((col - f).abs() < 0.02, "n={n}: column {col} vs {f}");
                assert!((row - 2. * f).abs() < 0.02, "n={n}: row {row} vs {}", 2. * f);
            }
        }
    }

    #[test]
    fn point_like_sersic_hst_odd() {
        point_like(Hst::new(), 65);
    }
    #[test]
    fn point_like_sersic_hst_even() {
        point_like(Hst::new(), 64);
    }
    #[test]
    fn point_like_sersic_gmt() {
        point_like(Gmt::new(), 128);
    }
}
