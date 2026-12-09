# recipe: speed_lines (+ impact frame)
source: own composition; ColorCorrectionEffect from the official doc (data/doc_m2.md: it only works in Lighting or on the camera) · confidence: hypothesis
intent: the anime "decisive blow" moment: radial lines around the target and 2 or 3 frames of colorless, high-contrast screen.
layers:
- lines: speed_lines texture facing the camera, large (covers the target and its surroundings), Lifetime 0.2 to 0.3, sharp frame switch.
- impact frame: ColorCorrectionEffect on the camera: Saturation -1 and Contrast 1 for 0.06 to 0.1 s, then back to 0 with set (a sharp cut, no tween).
- flash: black Highlight on the target (FillColor #000000, FillTransparency 0) during the impact frame: a dark silhouette against the bright screen.
timeline: impact frame and highlight at 0; lines at 0; everything returns at 0.08.
variations: Brightness 0.4 instead of Contrast for a white frame; invert (dark TintColor) for a negative frame.
pitfalls: an impact frame longer than 0.15 s tires the eye and can bother people sensitive to flashes; ColorCorrection off the camera or Lighting does not work.
starting point: recipes/speed_lines_anime.glint.
