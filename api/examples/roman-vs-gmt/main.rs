//! Roman Space Telescope vs. diffraction-limited Giant Magellan Telescope
//!
//! Simulates the same crowded stellar field (a Plummer-profile star cluster with a
//! steep luminosity function, reminiscent of the LMC/bulge fields of Roman's first
//! images) in H band (~ Roman F158) as seen by:
//!  * Roman: 2.36m aperture, 30% linear central obscuration, 6 spider struts,
//!    0.11arcsec WFI pixels
//!  * GMT: 25.5m, 7 segments, diffraction limited (perfect AO), Nyquist sampled
//!
//! The images are computed noiseless, in photons for the given exposure, and written
//! as raw little-endian f64 binary files (row-major, square) next to a JSON metadata
//! file. Sky background and photon noise are added in post-processing (`render.py`).
//!
//! Run with:
//! ```shell
//! cargo run --release --features parallel --example roman-vs-gmt
//! python3 examples/roman-vs-gmt/render.py
//! ```

use std::{env, fs, io::Write, path::Path};

use eyepiece::{Builder, Field, FieldBuilder, Gmt, Jwst, Observer, Photometry, PixelScale, Roman, Star};
use indicatif::{MultiProgress, ProgressBar, ProgressStyle};
use rand::{rngs::StdRng, Rng, SeedableRng};
use skyangle::{Conversion, SkyAngle};

/// Plummer-profile cluster with a power-law luminosity function dN/dm ∝ 10^(slope m)
fn cluster(
    n: usize,
    core_radius: f64, // arcsec
    box_width: f64,   // arcsec
    mag_range: (f64, f64),
    slope: f64,
    seed: u64,
) -> Vec<Star> {
    let mut rng = StdRng::seed_from_u64(seed);
    let (m_min, m_max) = mag_range;
    let a = 10f64.powf(slope * m_min);
    let b = 10f64.powf(slope * m_max);
    let mut stars = Vec::with_capacity(n);
    while stars.len() < n {
        // Plummer projected radius: inverse CDF of the surface density, r = a sqrt(u/(1-u))
        let u: f64 = rng.gen();
        let r = core_radius * (u / (1. - u)).sqrt();
        let o = 2. * std::f64::consts::PI * rng.gen::<f64>();
        let (x, y) = (r * o.cos(), r * o.sin());
        if x.abs() > 0.5 * box_width || y.abs() > 0.5 * box_width {
            continue;
        }
        // inverse CDF sampling of the power-law luminosity function
        let v: f64 = rng.gen();
        let m = (a + v * (b - a)).log10() / slope;
        stars.push(Star::new((SkyAngle::Arcsecond(x), SkyAngle::Arcsecond(y))).magnitude(m));
    }
    stars
}

/// JWST NIRCam short wavelength channel pixel scale [mas]
const JWST_NIRCAM_SW_PIXEL_MAS: f64 = 31.;
/// JWST collecting area [m^2] (the eyepiece JWST pupil has no gaps nor struts)
const JWST_AREA_M2: f64 = 25.4;

/// H band photometry at wavelength `lambda` [m]
fn h_band_at(lambda: f64) -> Photometry {
    let mut p: Photometry = "H".into();
    if let Photometry::H(data) = &mut p {
        data.wavelength = lambda;
    }
    p
}

fn write_f64(path: &Path, data: &[f64]) -> anyhow::Result<()> {
    let mut f = fs::File::create(path)?;
    let bytes: Vec<u8> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
    f.write_all(&bytes)?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    env_logger::init();
    let path = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("examples")
        .join("roman-vs-gmt");
    let data = path.join("data");
    fs::create_dir_all(&data)?;

    let band = "H";
    let exposure = 3600f64;
    let fov = 6f64; // arcsec
    let roman_pixel = Roman::WFI_PIXEL_SCALE; // arcsec

    let roman = Roman::new();
    let gmt = Gmt::new();
    println!("{roman}");
    println!("{gmt}");
    roman.show_pupil(Some(data.join("roman_pupil.png")))?;
    gmt.show_pupil(Some(data.join("gmt_pupil.png")))?;

    let stars = cluster(4000, 0.8, fov, (17., 31.), 0.3, 2026);
    {
        let mut f = fs::File::create(data.join("catalog.csv"))?;
        writeln!(f, "x_arcsec,y_arcsec,mag_{band}")?;
        for s in &stars {
            let (x, y) = s.coordinates;
            writeln!(f, "{},{},{}", x.to_radians().to_arcsec(), y.to_radians().to_arcsec(), s.magnitude)?;
        }
    }

    // --- single star PSFs (mag 0, 1s), for normalization and limiting magnitudes
    let psf_fov = 1.2f64; // arcsec
    let gmt_nyquist = SkyAngle::Radian(0.5 * 1.654e-6 / gmt.diameter());
    let mut psfs: Vec<(&str, Vec<f64>, f64)> = vec![];
    {
        let mut f: Field<Roman> = FieldBuilder::new(roman)
            .pixel_scale(SkyAngle::Arcsecond(roman_pixel))
            .field_of_view(SkyAngle::Arcsecond(1.65))
            .photometry(band)
            .build();
        psfs.push(("roman_psf_native", f.intensity(None), f.resolution()));
        let mut f: Field<Roman> = FieldBuilder::new(roman)
            .pixel_scale(gmt_nyquist)
            .field_of_view(SkyAngle::Arcsecond(psf_fov))
            .photometry(band)
            .build();
        psfs.push(("roman_psf_fine", f.intensity(None), f.resolution()));
        let mut f: Field<Gmt> = FieldBuilder::new(gmt.clone())
            .pixel_scale(PixelScale::Nyquist(1))
            .field_of_view(SkyAngle::Arcsecond(psf_fov))
            .photometry(band)
            .build();
        psfs.push(("gmt_psf", f.intensity(None), f.resolution()));
        // PSFs at the pivot wavelength of each instrument filter, for the depth comparison:
        // Roman WFI F158, JWST NIRCam F150W (31mas pixels), GMT H (MKO)
        let mut f: Field<Roman> = FieldBuilder::new(roman)
            .pixel_scale(SkyAngle::Arcsecond(roman_pixel))
            .field_of_view(SkyAngle::Arcsecond(1.65))
            .photometry(h_band_at(1.575e-6))
            .build();
        psfs.push(("roman_psf_f158", f.intensity(None), f.resolution()));
        let mut f: Field<Jwst> = FieldBuilder::new(Jwst::new())
            .pixel_scale(SkyAngle::MilliArcsec(JWST_NIRCAM_SW_PIXEL_MAS))
            .field_of_view(SkyAngle::Arcsecond(1.65))
            .photometry(h_band_at(1.501e-6))
            .build();
        psfs.push(("jwst_psf_f150w", f.intensity(None), f.resolution()));
        let mut f: Field<Gmt> = FieldBuilder::new(gmt.clone())
            .pixel_scale(PixelScale::Nyquist(1))
            .field_of_view(SkyAngle::Arcsecond(1.65))
            .photometry(h_band_at(1.635e-6))
            .build();
        psfs.push(("gmt_psf_h", f.intensity(None), f.resolution()));
    }
    for (name, psf, _) in &psfs {
        println!("{name}: total flux (mag 0, 1s) = {:.4e} ph", psf.iter().sum::<f64>());
        write_f64(&data.join(format!("{name}.f64")), psf)?;
    }

    // --- cluster fields
    // (the stars are split across threads, each thread computing a partial
    //  noiseless image of the same field; partial images are then summed)
    let n_thread = std::thread::available_parallelism()?.get();
    let chunk = stars.len().div_ceil(n_thread);
    let roman_builder = FieldBuilder::new(roman)
        .pixel_scale(SkyAngle::Arcsecond(roman_pixel))
        .field_of_view(SkyAngle::Arcsecond(fov))
        .photometry(band)
        .exposure(exposure);
    let gmt_builder = FieldBuilder::new(gmt.clone())
        .pixel_scale(PixelScale::Nyquist(1))
        .field_of_view(SkyAngle::Arcsecond(fov))
        .photometry(band)
        .exposure(exposure);
    let roman_field: Field<Roman> = roman_builder.clone().objects(stars.clone()).build();
    let gmt_field: Field<Gmt> = gmt_builder.clone().objects(stars.clone()).build();
    println!("{roman_field}");
    println!("{gmt_field}");
    let roman_res = roman_field.resolution();
    let gmt_res = gmt_field.resolution();

    let mbar = MultiProgress::new();
    let style = ProgressStyle::with_template(
        "{msg:>6}: [{eta:>4}] {bar:40.cyan/blue} {pos:>5}/{len:5}",
    )?;
    let rbar = mbar.add(ProgressBar::new(stars.len() as u64));
    rbar.set_style(style.clone());
    rbar.set_message("Roman");
    let gbar = mbar.add(ProgressBar::new(stars.len() as u64));
    gbar.set_style(style);
    gbar.set_message("GMT");

    let sum = |a: Option<Vec<f64>>, b: Vec<f64>| -> Option<Vec<f64>> {
        Some(match a {
            None => b,
            Some(mut a) => {
                a.iter_mut().zip(&b).for_each(|(a, b)| *a += b);
                a
            }
        })
    };
    let roman_img = std::thread::scope(|s| {
        let handles: Vec<_> = stars
            .chunks(chunk)
            .map(|sub| {
                let builder = roman_builder.clone();
                let bar = rbar.clone();
                s.spawn(move || {
                    let mut field: Field<Roman> = builder.objects(sub.to_vec()).build();
                    field.intensity(Some(bar))
                })
            })
            .collect();
        handles
            .into_iter()
            .fold(None, |a, h| sum(a, h.join().unwrap()))
            .unwrap()
    });
    let gmt_img = std::thread::scope(|s| {
        let handles: Vec<_> = stars
            .chunks(chunk)
            .map(|sub| {
                let builder = gmt_builder.clone();
                let bar = gbar.clone();
                s.spawn(move || {
                    let mut field: Field<Gmt> = builder.objects(sub.to_vec()).build();
                    field.intensity(Some(bar))
                })
            })
            .collect();
        handles
            .into_iter()
            .fold(None, |a, h| sum(a, h.join().unwrap()))
            .unwrap()
    });

    write_f64(&data.join("roman_field.f64"), &roman_img)?;
    write_f64(&data.join("gmt_field.f64"), &gmt_img)?;

    // metadata
    let mut meta = fs::File::create(data.join("meta.json"))?;
    let psf_meta: Vec<String> = psfs
        .iter()
        .map(|(name, psf, res)| {
            format!(
                r#""{name}": {{"n": {}, "pixel_mas": {}}}"#,
                (psf.len() as f64).sqrt() as usize,
                res.to_mas()
            )
        })
        .collect();
    writeln!(
        meta,
        r#"{{
  "band": "{band}",
  "wavelength_m": 1.654e-6,
  "zeropoint_ph_s_m2": 2.99e9,
  "exposure_s": {exposure},
  "fov_arcsec": {fov},
  "roman": {{"n": {}, "pixel_mas": {}, "area_m2": {}, "diameter_m": {}}},
  "gmt": {{"n": {}, "pixel_mas": {}, "area_m2": {}, "diameter_m": {}}},
  "jwst": {{"pixel_mas": {JWST_NIRCAM_SW_PIXEL_MAS}, "area_m2": {JWST_AREA_M2}, "model_area_m2": {}, "diameter_m": {}}},
  {}
}}"#,
        (roman_img.len() as f64).sqrt() as usize,
        roman_res.to_mas(),
        roman.area(),
        roman.diameter(),
        (gmt_img.len() as f64).sqrt() as usize,
        gmt_res.to_mas(),
        gmt.area(),
        gmt.diameter(),
        Jwst::new().area(),
        Jwst::new().diameter(),
        psf_meta.join(",\n  ")
    )?;

    println!("data written to {:?}", data);
    Ok(())
}
