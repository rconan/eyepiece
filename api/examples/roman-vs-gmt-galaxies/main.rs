//! Galaxies as seen by the Roman Space Telescope and a diffraction-limited GMT
//!
//! A 4"x4" H band (~ Roman F158) field with:
//!  * a clumpy star-forming spiral galaxy (exponential disk, bulge and two spiral arms
//!    of star-forming knots),
//!  * compact high-redshift galaxies and mergers,
//!  * a few foreground stars.
//!
//! The extended objects are Sérsic profiles convolved with each telescope PSF.
//! The images are computed noiseless, in photons for the given exposure, and written
//! as raw little-endian f64 binary files next to a JSON metadata file. Sky background
//! and photon noise are added in post-processing (`render.py`).
//!
//! ```shell
//! cargo run --release --example roman-vs-gmt-galaxies
//! python3 examples/roman-vs-gmt-galaxies/render.py
//! ```

use std::{env, f64::consts::PI, fs, io::Write, path::Path};

use eyepiece::{
    Builder, ExtendedObjects, Field, FieldBuilder, Gmt, Observer, PixelScale, Roman, Sersic, Star,
};
use rand::{rngs::StdRng, Rng, SeedableRng};
use skyangle::{Conversion, SkyAngle};

type Arcsec = SkyAngle<f64>;
fn arcsec(x: f64) -> Arcsec {
    SkyAngle::Arcsecond(x)
}
fn mas(x: f64) -> Arcsec {
    SkyAngle::MilliArcsec(x)
}

/// Clumpy spiral galaxy: disk + bulge + 2 arms of star-forming knots
fn spiral(center: (f64, f64), rng: &mut StdRng) -> Vec<Sersic> {
    let (x0, y0) = center;
    let incl_q = 0.7; // projected disk axis ratio
    let pa = 25f64.to_radians();
    let (spa, cpa) = pa.sin_cos();
    // sky position of a point (u,v) in the disk plane (arcsec)
    let project = |u: f64, v: f64| -> (Arcsec, Arcsec) {
        let v = v * incl_q;
        (arcsec(x0 + u * cpa - v * spa), arcsec(y0 + u * spa + v * cpa))
    };
    let mut comps = vec![
        Sersic::new(arcsec(0.42), 1.)
            .magnitude(21.8)
            .axis_ratio(incl_q)
            .position_angle(SkyAngle::Radian(pa))
            .center(project(0., 0.)),
        Sersic::new(mas(60.), 3.)
            .magnitude(23.3)
            .axis_ratio(0.85)
            .position_angle(SkyAngle::Radian(pa))
            .center(project(0., 0.)),
    ];
    // logarithmic spiral arms r = r0 exp(k θ)
    let (r0, k) = (0.12, 0.22);
    for arm in 0..2 {
        let phase = PI * arm as f64;
        let n_knot = 34;
        for i in 0..n_knot {
            let t = 3.4 * PI * i as f64 / n_knot as f64 + rng.gen_range(-0.08..0.08);
            let r = r0 * (k * t).exp() * rng.gen_range(0.93..1.07);
            let (s, c) = (t + phase).sin_cos();
            let size = rng.gen_range(6.0..22.0);
            let mag = rng.gen_range(25.3..28.0);
            comps.push(
                Sersic::new(mas(size), 0.5)
                    .magnitude(mag)
                    .center(project(r * c, r * s)),
            );
            // diffuse arm light
            if i % 2 == 0 {
                comps.push(
                    Sersic::new(mas(70.), 0.7)
                        .magnitude(26.0)
                        .axis_ratio(0.5)
                        .position_angle(SkyAngle::Radian(t + phase + PI / 2. + pa))
                        .center(project(r * c, r * s)),
                );
            }
        }
    }
    comps
}

/// Compact (high-redshift) galaxy, possibly clumpy or merging
fn compact(center: (f64, f64), rng: &mut StdRng) -> Vec<Sersic> {
    let n_comp = if rng.gen_bool(0.35) { rng.gen_range(2..5) } else { 1 };
    let mag_tot: f64 = rng.gen_range(24.0..28.5);
    (0..n_comp)
        .map(|i| {
            let (dx, dy) = if i == 0 {
                (0., 0.)
            } else {
                (rng.gen_range(-0.08..0.08), rng.gen_range(-0.08..0.08))
            };
            let re = 10f64.powf(rng.gen_range(1.1..2.0)); // 12-100mas
            Sersic::new(mas(re), rng.gen_range(0.6..3.5))
                .magnitude(mag_tot + 2.5 * (n_comp as f64).log10() + rng.gen_range(-0.5..0.5))
                .axis_ratio(rng.gen_range(0.35..1.0))
                .position_angle(SkyAngle::Radian(rng.gen_range(0.0..PI)))
                .center((arcsec(center.0 + dx), arcsec(center.1 + dy)))
        })
        .collect()
}

fn write_f64(path: &Path, data: &[f64]) -> anyhow::Result<()> {
    let bytes: Vec<u8> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
    fs::write(path, bytes)?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    env_logger::init();
    let path = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("examples")
        .join("roman-vs-gmt-galaxies");
    let data = path.join("data");
    fs::create_dir_all(&data)?;

    let band = "H";
    let exposure = 3600f64;
    let fov = 4f64; // arcsec
    let mut rng = StdRng::seed_from_u64(1904);

    // --- scene
    let mut galaxies: Vec<Sersic> = spiral((-0.55, 0.45), &mut rng);
    let n_spiral = galaxies.len();
    let mut n_compact = 0;
    while n_compact < 22 {
        let (x, y): (f64, f64) = (rng.gen_range(-1.85..1.85), rng.gen_range(-1.85..1.85));
        // keep clear of the spiral
        if (x + 0.55).hypot(y - 0.45) < 1.25 {
            continue;
        }
        galaxies.extend(compact((x, y), &mut rng));
        n_compact += 1;
    }
    let stars: Vec<Star> = vec![
        Star::new((arcsec(1.2), arcsec(1.4))).magnitude(20.5),
        Star::new((arcsec(-1.5), arcsec(-1.3))).magnitude(23.0),
        Star::new((arcsec(0.9), arcsec(-0.6))).magnitude(24.5),
    ];
    println!(
        "{} galaxy components ({} for the spiral), {} stars",
        galaxies.len(),
        n_spiral,
        stars.len()
    );
    let extended: ExtendedObjects = galaxies.into();

    let roman = Roman::new();
    let gmt = Gmt::new();

    let mut roman_field: Field<Roman> = FieldBuilder::new(roman)
        .pixel_scale(SkyAngle::Arcsecond(Roman::WFI_PIXEL_SCALE))
        .field_of_view(arcsec(fov))
        .photometry(band)
        .objects(stars.clone())
        .extended(extended.clone())
        .exposure(exposure)
        .build();
    let mut gmt_field: Field<Gmt> = FieldBuilder::new(gmt.clone())
        .pixel_scale(PixelScale::Nyquist(1))
        .field_of_view(arcsec(fov))
        .photometry(band)
        .objects(stars)
        .extended(extended)
        .exposure(exposure)
        .build();
    let (roman_res, gmt_res) = (roman_field.resolution(), gmt_field.resolution());

    let (roman_img, gmt_img) = std::thread::scope(|s| {
        let r = s.spawn(|| roman_field.intensity(None));
        let g = s.spawn(|| gmt_field.intensity(None));
        (r.join().unwrap(), g.join().unwrap())
    });
    println!(
        "total photons: Roman {:.4e}, GMT {:.4e} (ratio {:.1}, area ratio {:.1})",
        roman_img.iter().sum::<f64>(),
        gmt_img.iter().sum::<f64>(),
        gmt_img.iter().sum::<f64>() / roman_img.iter().sum::<f64>(),
        gmt.area() / roman.area()
    );
    write_f64(&data.join("roman_field.f64"), &roman_img)?;
    write_f64(&data.join("gmt_field.f64"), &gmt_img)?;

    let mut meta = fs::File::create(data.join("meta.json"))?;
    writeln!(
        meta,
        r#"{{
  "band": "{band}",
  "zeropoint_ph_s_m2": 2.99e9,
  "exposure_s": {exposure},
  "fov_arcsec": {fov},
  "spiral_center_arcsec": [-0.55, 0.45],
  "roman": {{"n": {}, "pixel_mas": {}, "area_m2": {}}},
  "gmt": {{"n": {}, "pixel_mas": {}, "area_m2": {}}}
}}"#,
        (roman_img.len() as f64).sqrt() as usize,
        roman_res.to_mas(),
        roman.area(),
        (gmt_img.len() as f64).sqrt() as usize,
        gmt_res.to_mas(),
        gmt.area(),
    )?;
    println!("data written to {:?}", data);
    Ok(())
}
