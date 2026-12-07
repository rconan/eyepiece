"""Render `cargo run --release --example roman-vs-gmt-galaxies` with sky background and photon noise.

Same assumptions as ../roman-vs-gmt/render.py: H band, Roman sky 22.0 mag/arcsec^2,
GMT sky 13.9 mag/arcsec^2, equal throughput, no read noise, GMT diffraction limited.
"""

import json
from pathlib import Path

import matplotlib.pyplot as plt
import numpy as np
from scipy.ndimage import uniform_filter
from matplotlib.patches import Rectangle

HERE = Path(__file__).parent
DATA = HERE / "data"
SKY = {"roman": 22.0, "gmt": 13.9}  # mag/arcsec^2
SEED = 1904

meta = json.loads((DATA / "meta.json").read_text())
zp, t_exp = meta["zeropoint_ph_s_m2"], meta["exposure_s"]
rng = np.random.default_rng(SEED)


def load(name, n):
    return np.fromfile(DATA / f"{name}.f64", dtype="<f8").reshape(n, n)


def extent(n, pix_mas):
    h = 0.5 * n * pix_mas * 1e-3
    return [-h, h, -h, h]


images = {}
for tel in ("roman", "gmt"):
    n, pix = meta[tel]["n"], meta[tel]["pixel_mas"]
    clean = load(f"{tel}_field", n)
    sky = zp * 10 ** (-0.4 * SKY[tel]) * meta[tel]["area_m2"] * (pix * 1e-3) ** 2 * t_exp
    noisy = rng.poisson(clean + sky).astype(float) - sky
    images[tel] = dict(img=noisy, clean=clean, sigma=np.sqrt(sky), n=n, pix=pix)
    print(f"{tel}: {n}x{n} px @ {pix:.2f} mas, sky {sky:.1f} ph/px")

# zoom on the compact galaxy with the largest flux within 0.15" away from the spiral and stars
g = images["gmt"]
xs = np.linspace(*extent(g["n"], g["pix"])[:2], g["n"])
X, Y = np.meshgrid(xs, -xs)
sx, sy = meta["spiral_center_arcsec"]
mask = (np.hypot(X - sx, Y - sy) > 1.3) & (np.abs(X) < 1.5) & (np.abs(Y) < 1.5)
for x, y in [(1.2, 1.4), (-1.5, -1.3), (0.9, -0.6)]:  # foreground stars
    mask &= np.hypot(X - x, Y - y) > 0.3
k = np.argmax(np.where(mask, uniform_filter(g["clean"], size=int(150 / g["pix"])), 0))
cz = (X.flat[k], Y.flat[k])

zooms = [("spiral", (sx, sy), 2.0), ("compact galaxy", cz, 0.7)]


def stretch(img, sigma, top, soft=3.0):
    return np.clip(np.arcsinh(img / (soft * sigma)) / top, 0, 1)


plt.rcParams.update(
    {
        "figure.facecolor": "black",
        "axes.facecolor": "black",
        "text.color": "white",
        "axes.labelcolor": "white",
        "xtick.color": "0.7",
        "ytick.color": "0.7",
        "axes.edgecolor": "0.4",
        "font.size": 11,
    }
)
LABEL = {
    "roman": f"Roman  2.36 m  ·  {meta['roman']['pixel_mas'] / 1e3:.2f}\"/px",
    "gmt": f"GMT  25.4 m diffraction limited  ·  {meta['gmt']['pixel_mas']:.1f} mas/px",
}
fig, axs = plt.subplots(3, 2, figsize=(12, 18.5))
for col, tel in enumerate(("roman", "gmt")):
    d = images[tel]
    ex = extent(d["n"], d["pix"])
    a = np.arcsinh(d["img"] / (3 * d["sigma"]))
    ax = axs[0, col]
    ax.imshow(stretch(d["img"], d["sigma"], np.percentile(a, 99.9)), cmap="afmhot", origin="upper", extent=ex, interpolation="nearest")
    ax.set_title(LABEL[tel], fontsize=13)
    ax.set_xlabel("arcsec")
    for name, (cx, cy), w in zooms:
        ax.add_patch(Rectangle((cx - w / 2, cy - w / 2), w, w, fill=False, ec="cyan", lw=1.2))
        ax.text(cx - w / 2, cy + w / 2 + 0.04, name, color="cyan", fontsize=10)
    xs = np.linspace(ex[0], ex[1], d["n"])
    for row, (name, (cx, cy), w) in enumerate(zooms, start=1):
        cut = np.ix_(np.abs(-xs - cy) <= w / 2, np.abs(xs - cx) <= w / 2)
        ax = axs[row, col]
        ax.imshow(stretch(d["img"], d["sigma"], max(a[cut].max(), np.arcsinh(10 / 3))), cmap="afmhot", origin="upper", extent=ex, interpolation="nearest")
        ax.set_xlim(cx - w / 2, cx + w / 2)
        ax.set_ylim(cy - w / 2, cy + w / 2)
        ax.set_title(f"{name} ({w:g}\"×{w:g}\")", color="cyan", fontsize=11)
        ax.set_xlabel("arcsec")
fig.suptitle(
    f"Galaxies in H band (≈F158), {t_exp / 3600:g} h exposure, sky + photon noise\n"
    "grey level ∝ asinh(signal / sky noise): equal brightness = equal detection significance",
    fontsize=13,
)
fig.tight_layout(rect=[0, 0, 1, 0.965])
fig.savefig(HERE / "roman_vs_gmt_galaxies.png", dpi=110)
print("saved", HERE / "roman_vs_gmt_galaxies.png")
