# recipe: lightning
source: own composition; Beam and Attachment from the official doc (data/doc_m2.md) · confidence: hypothesis
intent: an instant electric discharge between two points, zigzagging, that flickers and vanishes.
layers:
- core: 3 to 5 Beams in sequence between attachments in a zigzag (each Beam links two neighboring points), Width 0.3 to 0.6, no texture (solid line) or a thin texture, LightEmission 1.
- glow: a wider (Width 1.2) and transparent copy of the same Beams.
- sparks: sparks at the two end points.
- flash: strong, very short PointLight.
timeline: Beams on at 0 (Enabled = true), off at 0.08, back on at 0.12, and off at 0.18 (flickers twice).
variations: change the zigzag points on each flicker (set Position); sky bolt: the first point very high.
pitfalls: a high Segments does not make the line broken (a Beam is a smooth curve): the zigzag comes from several Beams, not one.
starting point: recipes/lightning_anime.glint.
