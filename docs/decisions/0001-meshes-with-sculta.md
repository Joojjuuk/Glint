# 0001 — Generate meshes with Sculta

Status: accepted; integration confirmed by a build test (2026-12-09)

## Context
Particle-only effects look flat: they have no volume when seen from above or from the side. Solid effects need 3D
meshes (rings, curved blades, shockwave cones, spheres, spirals) that Glint can generate, texture and animate.
Roblox Open Cloud accepts custom meshes uploaded as a `Model` asset in `.fbx`, `.gltf` or `.glb` format, up to
20 MB per call (source: create.roblox.com/docs/cloud/guides/usage-assets).

[Sculta](https://github.com/wrong-nebula/sculta) is a Rust 3D modeling engine built for AI agents. It exports
`.glb` (glTF 2.0) with generated UVs. License: GPL-3.0-or-later.

## Decision
Use Sculta to generate meshes. Glint is released under GPL-3.0-or-later.

## Alternatives considered
- A small built-in `.glb` writer for simple shapes: no dependency; kept as the fallback if Sculta does not build
  on every supported toolchain.
- Calling the Sculta CLI as an external program: no license impact, but one more tool to install.
- `EditableMesh` (mesh built at runtime in the game): no upload, but it requires enabling "Allow Mesh / Image
  APIs" in the experience and has a strict client memory budget.

## Consequences
- Glint's source is distributed under the GPL.
- Build time grows with the extra crates.

## Integration (confirmed)
- `sculta-core` is a git dependency pinned to a commit; it builds on the GNU toolchain with only serde,
  serde_json, thiserror and smallvec.
- Glint builds the vertices, faces and UVs itself (u along the length of the shape, v across it), so textures
  run along an arc. Sculta's own primitives carry no UVs and its `unwrap()` packs an atlas, which does not suit
  effect textures. Sculta writes the `.glb` (`TEXCOORD_0` keeps Glint's UVs).
- A `.glb` uploaded as a `Model` arrives as a `MeshPart`; 1 metre in the file is 1 stud.
- The uploaded mesh id cannot be read back without the Asset Delivery scope, so the exported effect loads the
  model on the server with `InsertService:LoadAsset` and clones its `MeshPart`.
