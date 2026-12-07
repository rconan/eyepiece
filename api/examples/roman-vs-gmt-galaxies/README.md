# Galaxies: Roman vs diffraction-limited GMT

H band (≈ Roman F158), 1 h exposure, 4"×4" field with a clumpy spiral galaxy,
compact high-redshift galaxies/mergers and a few foreground stars.

Galaxies are built from `eyepiece::Sersic` components passed to
`FieldBuilder::extended`; each telescope convolves them with its own PSF.

```shell
cargo run --release --example roman-vs-gmt-galaxies
python3 examples/roman-vs-gmt-galaxies/render.py
```

Sky (Roman 22.0, GMT 13.9 mag/arcsec²) and photon noise are added in `render.py`.
GMT resolves the spiral arms, star-forming knots and merging clumps that Roman blends
together; Roman, with its much darker sky, retains better sensitivity to the faint,
diffuse disk light (surface brightness sensitivity scales as √(area/sky), not with resolution).
