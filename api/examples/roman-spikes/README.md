# Roman diffraction spikes

Bright stars imaged by the Roman Space Telescope Wide Field Instrument, showing the 12
diffraction spikes of the Roman PSF (compare with the Carina Nebula field of the Roman first images).

![](roman_spikes.png)

* 48"x48" field at the native 0.11" WFI pixel scale, 300 s total exposure
* 5 bright stars (H = 9 to 12.5) and 300 field stars (H = 14 to 21), each with its own colour
* 15 monochromatic channels from 1.51 to 1.80 µm (H band), combined into an RGB composite
  (blue: short wavelengths, red: long wavelengths)
* Roman sky background (22.0 mag/arcsec² in H) and photon noise added in `render.py`

## Why 12 spikes?

A straight strut diffracts light into a line perpendicular to itself, and the diffraction
pattern of any pupil is centrosymmetric: each strut gives a line through the star, i.e. 2 spikes.
Parallel struts share the same spikes. Roman's 6 struts do not point at the center of the pupil:
they form 3 "V" pairs with 6 different orientations (18°, 42°, 78°, 103°, 137° and 161°),
hence 12 spikes in 6 close pairs. The strut geometry is fitted on the GalSim Roman pupil mask.

The spikes are about λ/L ≈ 0.4" wide (L ≈ 0.8 m strut length) and their length scales with
wavelength: they are bluer near the star and redder at their tips.
Along a spike the intensity decays as 1/r², faster between spikes (1/r³), so at large distance
only the spikes of bright stars remain visible above the sky.

## Notes

* The pupil is sampled at 5 mm (`Roman::new().pupil_sampling(5e-3)`): the diffraction
  pattern of each star then extends to ±λ/(2x5mm) ≈ ±34".
* Detector saturation is not modelled: the cores of the bright stars clip to white in the display.
* The colour saturation of the composite is boosted ×1.8 (H is a narrow band, so true colour
  differences are small).

```shell
cargo run --release --example roman-spikes
python3 examples/roman-spikes/render.py
```
