"""Colour composite of `cargo run --release --example roman-spikes`.

Each monochromatic H band channel gets the Roman sky background (22.0 mag/arcsec^2 in H)
and photon noise, then the channels are mapped from blue (1.51µm) to red (1.80µm)
and combined with an asinh stretch spanning ~6 decades, like press-release images.
Saturation is not modelled: the cores of the bright stars simply clip to white.
"""

import json
from pathlib import Path

import matplotlib.pyplot as plt
import numpy as np

HERE = Path(__file__).parent
DATA = HERE / "data"
SKY = 22.0  # mag/arcsec^2
rng = np.random.default_rng(2027)

meta = json.loads((DATA / "meta.json").read_text())
n, pix, lams = meta["n"], meta["pixel_mas"] * 1e-3, np.array(meta["wavelengths_um"])
t_ch = meta["exposure_s"] / len(lams)
sky = meta["zeropoint_ph_s_m2"] * 10 ** (-0.4 * SKY) * meta["area_m2"] * pix**2 * t_ch
chans = []
for i in range(len(lams)):
    clean = np.fromfile(DATA / f"roman_ch{i}.f64", dtype="<f8").reshape(n, n)
    chans.append(rng.poisson(clean + sky).astype(float) - sky)
chans = np.array(chans)
sigma = np.sqrt(sky)
print(f"{n}x{n} px @ {pix * 1e3:.0f} mas, sky {sky:.1f} ph/px/channel")

# wavelength -> RGB weights (blue, green, red hats across the band)
u = (lams - lams[0]) / (lams[-1] - lams[0])
w = np.stack([np.clip(1 - np.abs(u - c) / 0.5, 0, 1) for c in (1.0, 0.5, 0.0)])  # R, G, B
w /= w.sum(1, keepdims=True)
rgb = np.einsum("ck,kij->ijc", w, chans)

# asinh stretch on the luminance, colour from the channel ratios, boosted by SATURATE
# (H is a narrow band: the true colour differences are small)
SATURATE = 1.8
lum = np.clip(rgb.mean(-1), 0, None)
soft = 8.0 * sigma  # asinh knee above the noise: keeps the sky dark
top = np.arcsinh(np.percentile(lum, 99.98) / soft)
L = np.clip(np.arcsinh(lum / soft) / top, 0, 1) ** 1.3
chroma = rgb / np.maximum(lum, 1e-9)[..., None]
# cores fade to white, as saturated stars do
chroma = np.clip(1 + SATURATE * (chroma - 1) * (1 - L[..., None] ** 2), 0, None)
img = np.clip(L[..., None] * chroma, 0, 1)
img = np.clip(img + np.array([0.035, 0.02, 0.045]) * (1 - L[..., None]), 0, 1)  # dark violet sky tint

h = 0.5 * n * pix
fig, axs = plt.subplots(1, 2, figsize=(16, 8.6), facecolor="black")
for ax, (lim, title) in zip(
    axs,
    [(h, f'Roman WFI, H band (1.51–1.80 µm, {len(lams)} channels), {meta["exposure_s"]:g} s'), (9.0, "zoom on the two brightest stars (H = 9.0 and 9.4)")],
):
    c = (1.5, -1.0) if lim < h else (0, 0)
    ax.imshow(img, origin="upper", extent=[-h, h, -h, h], interpolation="bicubic")
    ax.set_xlim(c[0] - lim, c[0] + lim)
    ax.set_ylim(c[1] - lim, c[1] + lim)
    ax.set_title(title, color="white", fontsize=12)
    ax.set_xlabel("arcsec", color="0.7")
    ax.tick_params(colors="0.6")
    for s in ax.spines.values():
        s.set_color("0.3")
fig.suptitle(
    "eyepiece simulation: 12 diffraction spikes from Roman's 6 off-axis struts, "
    "blue at the star, red at the tips (spike length ∝ λ); colour saturation boosted ×1.8",
    color="white",
    fontsize=13,
)
fig.tight_layout(rect=[0, 0, 1, 0.96])
fig.savefig(HERE / "roman_spikes.png", dpi=110, facecolor="black")
plt.imsave(HERE / "roman_spikes_full.png", img, origin="upper")
print("saved", HERE / "roman_spikes.png")
