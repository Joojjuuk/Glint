# Roadmap

Glint is a single program (CLI + MCP server, written in Rust) that lets any AI create Roblox VFX it can actually
see and measure: the AI describes an effect in a `.glint` file, and Glint generates the textures, checks every
property against the Roblox reflection database, renders a preview, compares it with a reference video, exports
a ready-to-use model and uploads the assets.

## Done

- **Schema** — `glint spec` and `glint check`, backed by the Roblox reflection database.
- **Core** — ParticleEmitter, Attachment, PointLight, layers, variants, emit/set/tween.
- **Texture language** — procedural textures (arc, ring, star, spark, circle, rays, blob, brush strokes) with
  modifiers (rip, holes, sweep, grow, fade, streaks, erode, colour ramps) and validation.
- **Preview** — contact sheet and video of the simulated effect.
- **More objects** — Beam, Trail, mesh + Decal, Highlight, screen effects, motion paths.
- **MCP server** — the same commands exposed as tools for an AI client.
- **Video comparison** — `glint run --ref`: timing, coverage, colour and shape-change metrics, side by side.
- **Styles and recipes** — anime, realistic, cartoon and pixel styles; recipes for slash, impact, shockwave,
  projectile, aura, explosion, lightning, heal, magic circle and speed lines.
- **Roblox round trip** — `.rbxmx` export, `glint import`, asset upload through Open Cloud.

## Next

- **English** — the whole project (code, CLI, messages, recipes, docs) in English.
- **Solid effects** — 3D meshes animated from a start to an end state (rings, curved blades, shockwave cones,
  spheres, spirals), emitters and trails that sweep along the arc of a strike, camera shake and impact flash,
  and meshes drawn in the preview.

## Later

- More recipes built on solid effects.
- README with installation and usage guide, written once the phases above are finished.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
