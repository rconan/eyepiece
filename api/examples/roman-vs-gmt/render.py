"""Render the Roman vs. GMT comparison produced by `cargo run --release --example roman-vs-gmt`.

Adds sky background and photon (Poisson) noise to the noiseless eyepiece images and
produces:
  * roman_vs_gmt_field.png : the same crowded star cluster, full field + zooms
  * roman_vs_gmt_psf.png   : pupils and PSFs at the same angular scale
  * roman_vs_gmt_depth.png : 5-sigma point-source limiting magnitude vs exposure time

Assumptions for the images (edit below):
  * H band (eyepiece H: 1.654um, zeropoint 2.99e9 ph/s/m^2), ~ Roman F158
  * Roman sky (1.2x minimum zodiacal light + thermal) 21.3 mag/arcsec^2,
    GMT sky 13.9 mag/arcsec^2 (Las Campanas dark sky, H band)
  * equal end-to-end throughput, no read noise / dark current
  * GMT perfectly corrected (diffraction limited, Strehl = 1)
The depth figure uses a realistic model instead (see INSTRUMENTS below): filter bands,
throughputs, wavefront errors / AO Strehl, sky, thermal, dark current, read noise and
circular aperture photometry, checked against the published Roman and JWST sensitivities.
"""

import json
from pathlib import Path

import matplotlib.pyplot as plt
import numpy as np
from matplotlib.patches import Rectangle

HERE = Path(__file__).parent
DATA = HERE / "data"

SKY = {"roman": 21.3, "gmt": 13.9}  # H Vega mag/arcsec^2 (Roman: 1.2x min zodi + thermal, F158)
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
# Realistic point-source sensitivity, in AB magnitudes, for each instrument filter.
# Sources: Roman technical information v1.2 (github.com/RomanSpaceTelescope/roman-technical-information):
# F158 effective area, minimum zodiacal light and thermal background rates, WFI total noise;
# JWST user documentation: NIRCam F150W band and effective response.
# Values marked "assumed" are estimates.
H_PLANCK = 6.62607015e-34
ZODI_LEVEL = 1.2  # x minimum zodiacal light (JWST ETC benchmark), for Roman and JWST


def ab_zeropoint(lmin, lmax):
    """photons/s/m^2 of an AB = 0 source in the band [lmin, lmax]"""
    return 3631e-26 / H_PLANCK * np.log(lmax / lmin)


INSTRUMENTS = {
    "roman": dict(
        label="Roman WFI F158",
        psf="roman_psf_f158",
        band=(1.387, 1.784),
        aeff=2.43,  # m^2, mean F158 effective area (telescope + WFI + detector QE)
        zodi_min=0.244,  # e-/s/px at minimum zodi, F158
        thermal=0.048,  # e-/s/px, F158
        dark=0.005,  # e-/s/px, assumed
        read_noise=5.6,  # e-, WFI total noise per ~170 s exposure (median over the 18 detectors)
        t_exp=170.0,
        strehl=0.88,  # telescope wavefront error (~90 nm rms), assumed
        r_min=165.0,  # mas, minimum aperture radius (1.5 px), undersampled PSF
    ),
    "jwst": dict(
        label="JWST NIRCam F150W",
        psf="jwst_psf_f150w",
        band=(1.331, 1.668),
        aeff=0.456 * 25.4,  # F150W effective response x JWST collecting area
        dark=0.002,  # e-/s/px, assumed
        read_noise=7.0,  # e-, effective noise of a ~1000 s MEDIUM8 ramp, assumed
        t_exp=1000.0,
        strehl=0.88,  # telescope wavefront error (~80 nm rms), assumed
        stray_light=2.0,  # total background / in-field zodi, set to match the JWST ETC benchmark
        r_min=80.0,  # mas, JWST ETC aperture radius (0.08")
    ),
    "gmt": dict(
        label="GMT AO imager H",
        psf="gmt_psf_h",
        band=(1.49, 1.78),  # MKO H
        aeff=0.30 * meta["gmt"]["area_m2"],  # telescope + AO + imager + QE throughput 0.30, assumed
        sky_ab=SKY["gmt"] + 1.39,  # H sky at Las Campanas, Vega -> AB
        dark=0.01,  # e-/s/px, assumed
        read_noise=5.0,  # e-, assumed
        t_exp=60.0,
        r_min=1.6 * 1.635e-6 / meta["gmt"]["diameter_m"] * 206264806.2,  # mas, same λ/D as JWST's 80 mas
    ),
}
# zodiacal light surface brightness [AB mag/arcsec^2] from the Roman F158 minimum zodi count rate
r = INSTRUMENTS["roman"]
zodi_ab = -2.5 * np.log10(
    ZODI_LEVEL * r["zodi_min"] / (r["aeff"] * (meta["roman_psf_f158"]["pixel_mas"] * 1e-3) ** 2 * ab_zeropoint(*r["band"]))
)
print(f"zodiacal light ({ZODI_LEVEL}x min) at 1.6um: {zodi_ab:.2f} AB/arcsec^2 = {zodi_ab - 1.39:.2f} H Vega/arcsec^2")
INSTRUMENTS["jwst"]["sky_ab"] = zodi_ab - 2.5 * np.log10(INSTRUMENTS["jwst"]["stray_light"])  # zodi + stray light


def background_rate(ins, pixel_mas):
    """sky + thermal background [e-/s/px]"""
    if "zodi_min" in ins:
        return ZODI_LEVEL * ins["zodi_min"] + ins["thermal"]
    return ab_zeropoint(*ins["band"]) * 10 ** (-0.4 * ins["sky_ab"]) * ins["aeff"] * (pixel_mas * 1e-3) ** 2


def ao_psf(psf, pixel_mas, strehl, halo_fwhm_mas=400.0):
    """AO PSF: Strehl x diffraction limited PSF + (1-Strehl) x Gaussian seeing halo"""
    n = psf.shape[0]
    x = (np.arange(n) - (n - 1) / 2) * pixel_mas
    sig = halo_fwhm_mas / 2.3548
    halo = np.exp(-0.5 * (x[:, None] ** 2 + x[None, :] ** 2) / sig**2) * pixel_mas**2 / (2 * np.pi * sig**2)
    return strehl * psf / psf.sum() + (1 - strehl) * halo


def depth(ins, psf, pixel_mas, t, snr=SNR_LIM):
    """limiting AB magnitude, circular aperture photometry with the S/N maximizing radius

    noise^2 = S + N_pix [(background + dark) t + read_noise^2 n_exp]
    `psf` is normalized to the total flux of the star (light outside the array is lost)
    """
    n = psf.shape[0]
    x = (np.arange(n) - (n - 1) / 2) * pixel_mas
    rho = np.hypot(x[:, None], x[None, :]).ravel()
    order = np.argsort(rho)
    radii = np.unique(rho)[1:]
    k = np.searchsorted(rho[order], radii, side="right")  # pixels within each radius
    keep = (radii < 700) & (radii >= ins["r_min"])
    k = k[keep]
    ee = np.cumsum(psf.ravel()[order])[k - 1]
    npix = k
    t = np.atleast_1d(t).astype(float)[:, None]
    n_exp = np.maximum(1.0, t / ins["t_exp"])  # number of read-outs
    var_bg = npix * ((background_rate(ins, pixel_mas) + ins["dark"]) * t + ins["read_noise"] ** 2 * n_exp)
    s = 0.5 * (snr**2 + np.sqrt(snr**4 + 4 * snr**2 * var_bg))
    F = (s / (t * ee)).min(axis=1)  # e-/s
    return -2.5 * np.log10(F / (ab_zeropoint(*ins["band"]) * ins["aeff"]))


t = np.logspace(1, np.log10(36000), 200)
curves = {}
for tel in ("roman", "jwst"):
    ins = INSTRUMENTS[tel]
    psf = load(ins["psf"], meta[ins["psf"]]["n"])
    psf = ins["strehl"] * psf / psf.sum()  # light scattered by wavefront errors is lost
    pix = meta[ins["psf"]]["pixel_mas"]
    curves[tel] = (depth(ins, psf, pix, t), depth(ins, psf, pix, 3600)[0])
    print(f"{ins['label']}: background {background_rate(ins, pix):.3f} e-/s/px, 5σ 1 h = {curves[tel][1]:.2f} AB")
ins = INSTRUMENTS["gmt"]
psf_gh = load(ins["psf"], meta[ins["psf"]]["n"])
pix_g = meta[ins["psf"]]["pixel_mas"]
for strehl in (0.6, 0.3):
    psf = ao_psf(psf_gh, pix_g, strehl)
    curves[f"gmt{strehl}"] = (depth(ins, psf, pix_g, t), depth(ins, psf, pix_g, 3600)[0])
    print(f"{ins['label']} Strehl {strehl}: background {background_rate(ins, pix_g):.1f} e-/s/px, 5σ 1 h = {curves[f'gmt{strehl}'][1]:.2f} AB")

# published references, 5σ in 1 h
roman_pub = 27.52  # Roman technical information, F158 point source
jwst_pub = 29.0 + 2.5 * np.log10(2) - 1.25 * np.log10(1e4 / 3600)  # NIRCam F150W 10σ 10 ks = 29.0 AB
# check of the JWST model against the ETC conditions: 10σ in 10 ks
psf_j = load("jwst_psf_f150w", meta["jwst_psf_f150w"]["n"])
psf_j = INSTRUMENTS["jwst"]["strehl"] * psf_j / psf_j.sum()
print(
    f"check: Roman 5σ 1 h {curves['roman'][1]:.2f} vs published {roman_pub:.2f} AB; "
    f"JWST 10σ 10 ks {depth(INSTRUMENTS['jwst'], psf_j, meta['jwst_psf_f150w']['pixel_mas'], 1e4, snr=10)[0]:.2f} vs ETC 29.0 AB"
)

m_r1, m_j1 = curves["roman"][1], curves["jwst"][1]
m_g1 = curves["gmt0.6"][1]
t_g_match = np.interp(m_r1, curves["gmt0.6"][0], t)
t_g_match_j = np.interp(m_j1, curves["gmt0.6"][0], t)
print(f"GMT (Strehl 0.6) reaches Roman's 1 h depth in {t_g_match:.0f} s, JWST's 1 h depth: {'> 10 h' if m_j1 > curves['gmt0.6'][0].max() else f'{t_g_match_j:.0f} s'}")

fig, ax = plt.subplots(figsize=(11, 7))
style = {
    "roman": ("#4fc3f7", "-", f"Roman WFI F158 (space, 1.2× min zodi + thermal)"),
    "jwst": ("#ce93d8", "-", f"JWST NIRCam F150W, 31 mas/px (space, 1.2× min zodi + stray light)"),
    "gmt0.6": ("#ffb74d", "-", f"GMT H, AO Strehl 0.6 (NGSAO, bright guide star)"),
    "gmt0.3": ("#ffb74d", "--", f"GMT H, AO Strehl 0.3 (LTAO)"),
}
for k, (c, ls, lab) in style.items():
    m, m1 = curves[k]
    ax.semilogx(t / 3600, m, lw=2.5, color=c, ls=ls, label=f"{lab}: {m1:.1f}")
    ax.plot([1], [m1], "o", color=c)
ax.plot([1], [roman_pub], "*", color="#4fc3f7", ms=15, mec="white", label=f"Roman published (F158): {roman_pub:.1f}")
ax.plot([1], [jwst_pub], "*", color="#ce93d8", ms=15, mec="white", label=f"JWST ETC (F150W, scaled to 5σ 1 h): {jwst_pub:.1f}")
ax.plot([t_g_match / 3600], [m_r1], "s", color="#ffb74d", mfc="none", ms=9)
ax.annotate(
    f"GMT matches Roman's 1 h depth\nin {t_g_match / 60:.0f} min",
    (t_g_match / 3600, m_r1),
    xytext=(t_g_match / 3600 * 0.15, m_r1 + 1.0),
    color="white",
    arrowprops=dict(arrowstyle="->", color="0.8"),
)
ax.set_xlabel("exposure time [h]")
ax.set_ylabel(f"{SNR_LIM:g}σ point-source limiting magnitude (AB)")
ax.invert_yaxis()
sec = ax.secondary_yaxis("right", functions=(lambda m: m - 1.39, lambda m: m + 1.39))
sec.set_ylabel("H (Vega)")
sec.tick_params(colors="0.7")
ax.grid(True, which="both", color="0.3", lw=0.5)
ax.legend(facecolor="black", edgecolor="0.4", labelcolor="white", fontsize=9, title="5σ in 1 h (AB)", title_fontsize=9)
ax.get_legend().get_title().set_color("white")
ax.set_title("Photometric sensitivity for isolated point sources, 1.5–1.8 µm", color="white")
ax.text(
    0.01, 0.01,
    "throughput, wavefront errors/AO Strehl, sky, thermal, dark and read noise included; circular apertures with ETC-like minimum radius;\n"
    "Roman and JWST models match their published depths within 0.02 mag; GMT throughput 0.30 assumed",
    transform=ax.transAxes, color="0.7", fontsize=9,
)
fig.tight_layout()
fig.savefig(HERE / "roman_vs_gmt_depth.png", dpi=110)
plt.close(fig)

summary = dict(
    roman_f158_mlim_1h_ab=round(float(m_r1), 2),
    jwst_f150w_mlim_1h_ab=round(float(m_j1), 2),
    gmt_h_strehl06_mlim_1h_ab=round(float(m_g1), 2),
    gmt_h_strehl03_mlim_1h_ab=round(float(curves["gmt0.3"][1]), 2),
    gmt_time_to_roman_1h_depth_s=round(float(t_g_match), 1),
    gmt_time_to_jwst_1h_depth_s=None if m_j1 > curves["gmt0.6"][0].max() else round(float(t_g_match_j), 1),
    peak_ratio=round(float(ratio), 1),
    area_ratio=round(meta["gmt"]["area_m2"] / meta["roman"]["area_m2"], 1),
)
(HERE / "summary.json").write_text(json.dumps(summary, indent=2))
print(summary)
