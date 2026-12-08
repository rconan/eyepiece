//! Diffraction spikes of bright stars seen by the Roman Space Telescope
//!
//! A 48"x48" field with a few bright (H = 9 to 12.5) stars and fainter field stars,
//! imaged in 15 monochromatic channels spanning the H band (1.51 to 1.80µm).
//! Each star has its own color: its magnitude changes linearly with wavelength.
//!
//! The 6 off-axis struts of the Roman pupil give 12 diffraction spikes,
//! and the spike length scales with wavelength: in the color composite made by
//! `render.py` the spikes are blue near the star and red at their tips.
//!
//! The images are noiseless, in photons, written as raw little-endian f64 files
//! next to a JSON metadata file. Sky background and photon noise are added by `render.py`.
//!
//! ```shell
//! cargo run --release --example roman-spikes
//! python3 examples/roman-spikes/render.py
//! ```

use std::{env, fs, io::Write, path::Path};

use eyepiece::{Builder, Field, FieldBuilder, Photometry, Roman, Star};
use rand::{rngs::StdRng, Rng, SeedableRng};
use skyangle::SkyAngle;

fn arcsec(x: f64) -> SkyAngle<f64> {
    SkyAngle::Arcsecond(x)
}

/// H band photometry at wavelength `lambda` [m]
fn h_channel(lambda: f64) -> Photometry {
    let mut p: Photometry = "H".into();
    if let Photometry::H(data) = &mut p {
        data.wavelength = lambda;
    }
    p
}

/// (x ["], y ["], H magnitude, color: magnitude change per µm, < 0 for red stars)
type StarSpec = (f64, f64, f64, f64);

fn main() -> anyhow::Result<()> {
    env_logger::init();
    let path = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("examples")
        .join("roman-spikes");
    let data = path.join("data");
    fs::create_dir_all(&data)?;

    let fov = 48f64; // arcsec
    let pixel_scale = Roman::WFI_PIXEL_SCALE; // arcsec
    let exposure = 300f64; // total exposure, shared among the channels
    let wavelengths: Vec<f64> = (0..15).map(|i| 1.51e-6 + 0.29e-6 * i as f64 / 14.).collect();

    // bright stars: an orange giant, a blue-white star, a white star and a red one
    let mut stars: Vec<StarSpec> = vec![
        (-4.0, 3.0, 9.0, -6.0),
        (7.0, -5.0, 9.4, 6.0),
        (-13.0, -11.0, 11.0, 0.0),
        (14.0, 13.0, 11.5, -8.0),
        (-15.0, 15.0, 12.5, 3.0),
    ];
    // field stars
    let mut rng = StdRng::seed_from_u64(2027);
    for _ in 0..300 {
        let m: f64 = 14.0 + 7.0 * rng.gen_range(0f64..1.).powf(0.6);
        stars.push((
            rng.gen_range(-23.5..23.5),
            rng.gen_range(-23.5..23.5),
            m,
            rng.gen_range(-8.0..5.0),
        ));
    }

    // 5mm pupil sampling: the spikes extend ±34" away from each star
    let roman = Roman::new().pupil_sampling(5e-3);
    println!("{roman}");
    let n_channel = wavelengths.len() as f64;
    let images: Vec<Vec<f64>> = std::thread::scope(|s| {
        let handles: Vec<_> = wavelengths
            .iter()
            .map(|&lambda| {
                let stars: Vec<Star> = stars
                    .iter()
                    .map(|&(x, y, m, c)| {
                        Star::new((arcsec(x), arcsec(y)))
                            .magnitude(m + c * (lambda - 1.654e-6) * 1e6)
                    })
                    .collect();
                s.spawn(move || {
                    let mut field: Field<Roman> = FieldBuilder::new(roman)
                        .pixel_scale(arcsec(pixel_scale))
                        .field_of_view(arcsec(fov))
                        .photometry(h_channel(lambda))
                        .objects(stars)
                        .exposure(exposure / n_channel)
                        .build();
                    field.intensity(None)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let n = (images[0].len() as f64).sqrt() as usize;
    for (i, (img, lambda)) in images.iter().zip(&wavelengths).enumerate() {
        let bytes: Vec<u8> = img.iter().flat_map(|x| x.to_le_bytes()).collect();
        fs::write(data.join(format!("roman_ch{i}.f64")), bytes)?;
        println!(
            "λ={:.3}µm: {n}x{n} px, {:.4e} ph",
            lambda * 1e6,
            img.iter().sum::<f64>()
        );
    }

    let mut meta = fs::File::create(data.join("meta.json"))?;
    writeln!(
        meta,
        r#"{{
  "zeropoint_ph_s_m2": 2.99e9,
  "exposure_s": {exposure},
  "fov_arcsec": {fov},
  "n": {n},
  "pixel_mas": {},
  "area_m2": {},
  "wavelengths_um": {:?}
}}"#,
        pixel_scale * 1e3,
        eyepiece::Observer::area(&roman),
        wavelengths.iter().map(|l| (l * 1e9).round() / 1e3).collect::<Vec<_>>()
    )?;
    println!("data written to {:?}", data);
    Ok(())
}
