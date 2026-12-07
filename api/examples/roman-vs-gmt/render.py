"""Render the Roman vs. GMT comparison produced by `cargo run --release --example roman-vs-gmt`.

Adds sky background and photon (Poisson) noise to the noiseless eyepiece images and
produces:
  * roman_vs_gmt_field.png : the same crowded star cluster, full field + zooms
  * roman_vs_gmt_psf.png   : pupils and PSFs at the same angular scale
  * roman_vs_gmt_depth.png : 5-sigma point-source limiting magnitude vs exposure time

Assumptions (edit below):
  * H band (eyepiece H: 1.654um, zeropoint 2.99e9 ph/s/m^2), ~ Roman F158
  * Roman sky (zodiacal + thermal) 22.0 mag/arcsec^2, GMT sky 13.9 mag/arcsec^2
    (Las Campanas dark sky, H band)
  * equal end-to-end throughput, no read noise / dark current
  * GMT perfectly corrected (diffraction limited, Strehl = 1)
"""

import json
from pathlib import Path

import matplotlib.pyplot as plt
import numpy as np
from matplotlib.patches import Rectangle

HERE = Path(__file__).parent
DATA = HERE / "data"

SKY = {"roman": 22.0, "gmt": 13.9}  # mag/arcsec^2
THROUGHPUT = {"roman": 1.0, "gmt": 1.0}
SEED = 2026
SNR_LIM = 5.0

meta = json.loads((DATA / "meta.json").read_text())
zp = meta["zeropoint_ph_s_m2"]
t_exp = meta["exposure_s"]
fov = meta["fov_arcsec"]
rng = np.random.default_rng(SEED)


def load(name, n):
    return np.fromfile(DATA / f"{name}.f64", dtype="<f8").reshape(n, n)


def sky_rate(tel, pixel_mas):
    """sky photons / s / pixel"""
    pix_area = (pixel_mas * 1e-3) ** 2
    return zp * 10 ** (-0.4 * SKY[tel]) * meta[tel]["area_m2"] * pix_area * THROUGHPUT[tel]


# ---------------------------------------------------------------- normalization check
for tel, psf in [("roman", "roman_psf_native"), ("gmt", "gmt_psf")]:
    p = load(psf, meta[psf]["n"])
    print(
        f"{psf:18s}: sum = {p.sum():.4e} ph, expected zp*area = {zp * meta[tel]['area_m2']:.4e} ph"
        f" (ratio {p.sum() / (zp * meta[tel]['area_m2']):.3f})"
    )

# ---------------------------------------------------------------- noisy images
images = {}
for tel in ("roman", "gmt"):
    n, pix = meta[tel]["n"], meta[tel]["pixel_mas"]
    img = load(f"{tel}_field", n) * THROUGHPUT[tel]
    sky = sky_rate(tel, pix) * t_exp
    noisy = rng.poisson(img + sky).astype(float) - sky
    sigma = np.sqrt(sky)
    images[tel] = dict(img=noisy, sigma=sigma, pix=pix, n=n, sky=sky)
    print(f"{tel}: {n}x{n} px @ {pix:.2f} mas, sky = {sky:.1f} ph/px in {t_exp:.0f}s")


def stretch(img, sigma, soft=3.0, top=None):
    """asinh stretch in units of the sky noise: same detection significance -> same grey level"""
    x = np.arcsinh(img / (soft * sigma))
    top = top or np.percentile(x, 99.95)
    return np.clip(x / top, 0, 1)


def extent(n, pix):
    h = 0.5 * n * pix * 1e-3
    return [-h, h, -h, h]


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
CMAP = "afmhot"
LABEL = {
    "roman": f"Roman  2.36 m  ·  {meta['roman']['pixel_mas'] / 1e3:.2f}\"/px",
    "gmt": f"GMT  25.4 m diffraction limited  ·  {meta['gmt']['pixel_mas']:.1f} mas/px",
}

# ---------------------------------------------------------------- figure 1: field
zooms = [
    ("core", (0.0, 0.0), 1.0),  # center, width (arcsec)
    ("outskirts", (1.6, -1.6), 1.0),
]
fig, axs = plt.subplots(3, 2, figsize=(12, 18.5))
for col, tel in enumerate(("roman", "gmt")):
    d = images[tel]
    s = stretch(d["img"], d["sigma"])
    ax = axs[0, col]
    ax.imshow(s, cmap=CMAP, origin="upper", extent=extent(d["n"], d["pix"]), interpolation="nearest")
    ax.set_title(LABEL[tel], color="white", fontsize=13)
    ax.set_xlabel("arcsec")
    for name, (cx, cy), w in zooms:
        ax.add_patch(Rectangle((cx - w / 2, cy - w / 2), w, w, fill=False, ec="cyan", lw=1.2))
        ax.text(cx - w / 2, cy + w / 2 + 0.05, name, color="cyan", fontsize=10)
    for row, (name, (cx, cy), w) in enumerate(zooms, start=1):
        ax = axs[row, col]
        ex = extent(d["n"], d["pix"])
        xs = np.linspace(ex[0], ex[1], d["n"])
        cut = np.ix_(np.abs(-xs - cy) <= w / 2, np.abs(xs - cx) <= w / 2)
        zs = stretch(d["img"], d["sigma"], top=np.arcsinh(d["img"][cut] / (3 * d["sigma"])).max())
        ax.imshow(zs, cmap=CMAP, origin="upper", extent=extent(d["n"], d["pix"]), interpolation="nearest")
        ax.set_xlim(cx - w / 2, cx + w / 2)
        ax.set_ylim(cy - w / 2, cy + w / 2)
        ax.set_title(f"{name} ({w:g}\"×{w:g}\")", color="cyan", fontsize=11)
        ax.set_xlabel("arcsec")
fig.suptitle(
    f"Same star cluster, H band (≈F158), {t_exp / 3600:g} h exposure, sky + photon noise\n"
    "grey level ∝ asinh(signal / sky noise): equal brightness = equal detection significance",
    color="white",
    fontsize=13,
)
fig.tight_layout(rect=[0, 0, 1, 0.965])
fig.savefig(HERE / "roman_vs_gmt_field.png", dpi=110)
plt.close(fig)

# ---------------------------------------------------------------- figure 2: pupils & PSFs
fig, axs = plt.subplots(2, 3, figsize=(15, 10.5))
for row, tel in enumerate(("roman", "gmt")):
    pup = plt.imread(DATA / f"{tel}_pupil.png")
    D = meta[tel]["diameter_m"]
    axs[row, 0].imshow(pup, extent=[-D / 2, D / 2, -D / 2, D / 2], origin="lower")
    axs[row, 0].set_title(f"{tel.upper()} pupil", color="white")
    axs[row, 0].set_xlabel("m")
gmt_lim = 12.75  # m, half-size for both pupils on the same physical scale
for ax in axs[:, 0]:
    ax.set_xlim(-gmt_lim, gmt_lim)
    ax.set_ylim(-gmt_lim, gmt_lim)

psf_r = load("roman_psf_fine", meta["roman_psf_fine"]["n"])
psf_g = load("gmt_psf", meta["gmt_psf"]["n"])
pix = meta["gmt_psf"]["pixel_mas"]
peak = psf_g.max()
for row, (tel, p) in enumerate([("roman", psf_r), ("gmt", psf_g)]):
    ex = extent(p.shape[0], pix)
    # same photon scale: both telescopes, same star, same exposure
    axs[row, 1].imshow(np.log10(np.maximum(p / peak, 1e-7)), cmap="magma", vmin=-6, vmax=0, origin="lower", extent=ex)
    axs[row, 1].set_title(f"{tel.upper()} PSF, same star (log, common scale)", color="white", fontsize=11)
    axs[row, 1].set_xlabel("arcsec")
    axs[row, 2].imshow(p / peak, cmap="magma", vmin=0, vmax=1 if tel == "gmt" else p.max() / peak, origin="lower", extent=ex)
    w = 0.25 if tel == "roman" else 0.05
    axs[row, 2].set_xlim(-w, w)
    axs[row, 2].set_ylim(-w, w)
    axs[row, 2].set_title(f"{tel.upper()} PSF core ({2 * w:g}\" box, linear)", color="white", fontsize=11)
    axs[row, 2].set_xlabel("arcsec")
# overlay Roman native pixel grid on the Roman core
rp = meta["roman"]["pixel_mas"] * 1e-3
for k in np.arange(-3, 4) + 0.5:
    axs[0, 2].axvline(k * rp, color="cyan", lw=0.6, alpha=0.6)
    axs[0, 2].axhline(k * rp, color="cyan", lw=0.6, alpha=0.6)
axs[0, 2].text(-0.24, 0.22, "cyan: Roman WFI pixels", color="cyan", fontsize=9)
ratio = psf_g.max() / psf_r.max()
fig.suptitle(
    f"H band PSFs at the same angular scale ({pix:.1f} mas/px). "
    f"GMT peak intensity is {ratio:,.0f}× Roman's for the same star",
    color="white",
    fontsize=13,
)
fig.tight_layout(rect=[0, 0, 1, 0.96], h_pad=2.5)
fig.savefig(HERE / "roman_vs_gmt_psf.png", dpi=100)
plt.close(fig)


# ---------------------------------------------------------------- figure 3: depth
def limiting_mag(psf, tel, pixel_mas, t):
    """5-sigma limiting magnitude with the optimal (S/N maximizing) pixel aperture"""
    p = np.sort(psf.ravel())[::-1]
    p = p / p.sum()
    ee = np.cumsum(p)
    npix = np.arange(1, ee.size + 1)
    B = sky_rate(tel, pixel_mas)
    t = np.atleast_1d(t)[:, None]
    # s = F t EE solves s^2 - SNR^2 s - SNR^2 B t N = 0
    s = 0.5 * (SNR_LIM**2 + np.sqrt(SNR_LIM**4 + 4 * SNR_LIM**2 * B * t * npix))
    F = (s / (t * ee)).min(axis=1)
    return -2.5 * np.log10(F / (zp * meta[tel]["area_m2"] * THROUGHPUT[tel]))


t = np.logspace(1, np.log10(36000), 200)
psf_rn = load("roman_psf_native", meta["roman_psf_native"]["n"])
m_r = limiting_mag(psf_rn, "roman", meta["roman_psf_native"]["pixel_mas"], t)
m_g = limiting_mag(psf_g, "gmt", meta["gmt_psf"]["pixel_mas"], t)
m_r1 = limiting_mag(psf_rn, "roman", meta["roman_psf_native"]["pixel_mas"], 3600)[0]
m_g1 = limiting_mag(psf_g, "gmt", meta["gmt_psf"]["pixel_mas"], 3600)[0]
t_g_match = np.interp(m_r1, m_g, t)
print(f"5σ H limiting magnitude in 1 h: Roman {m_r1:.2f}, GMT {m_g1:.2f} (Δ = {m_g1 - m_r1:.2f} mag)")
print(f"GMT reaches Roman's 1 h depth in {t_g_match:.0f} s ({3600 / t_g_match:.0f}× faster)")

fig, ax = plt.subplots(figsize=(10, 6.5))
ax.semilogx(t / 3600, m_r, lw=2.5, color="#4fc3f7", label="Roman (space, 22.0 mag/□\" sky)")
ax.semilogx(t / 3600, m_g, lw=2.5, color="#ffb74d", label="GMT diffraction limited (ground, 13.9 mag/□\" sky)")
ax.axhline(m_r1, color="#4fc3f7", ls=":", lw=1)
ax.plot([1], [m_r1], "o", color="#4fc3f7")
ax.plot([1], [m_g1], "o", color="#ffb74d")
ax.plot([t_g_match / 3600], [m_r1], "s", color="#ffb74d", mfc="none", ms=9)
ax.annotate(
    f"GMT matches Roman's 1 h depth\nin {t_g_match / 60:.1f} min",
    (t_g_match / 3600, m_r1),
    xytext=(t_g_match / 3600 * 0.25, m_r1 + 1.0),
    color="white",
    arrowprops=dict(arrowstyle="->", color="0.8"),
)
ax.annotate(f"+{m_g1 - m_r1:.1f} mag in 1 h", (1, m_g1), xytext=(1.3, m_g1 + 0.1), color="white")
ax.set_xlabel("exposure time [h]")
ax.set_ylabel(f"{SNR_LIM:g}σ point-source limiting magnitude (H, Vega)")
ax.invert_yaxis()
ax.grid(True, which="both", color="0.3", lw=0.5)
ax.legend(facecolor="black", edgecolor="0.4", labelcolor="white")
ax.set_title("Photometric sensitivity for isolated point sources", color="white")
fig.tight_layout()
fig.savefig(HERE / "roman_vs_gmt_depth.png", dpi=110)
plt.close(fig)

summary = dict(
    roman_mlim_1h=round(float(m_r1), 2),
    gmt_mlim_1h=round(float(m_g1), 2),
    gmt_time_to_roman_1h_depth_s=round(float(t_g_match), 1),
    peak_ratio=round(float(ratio), 1),
    area_ratio=round(meta["gmt"]["area_m2"] / meta["roman"]["area_m2"], 1),
)
(HERE / "summary.json").write_text(json.dumps(summary, indent=2))
print(summary)
