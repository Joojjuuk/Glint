# Official docs facts for milestone 2 (get_roblox_docs, last_updated 2026-12-07)

Beam
- "a beam must be a descendant of the Workspace with its Attachment0 and Attachment1 properties set to Attachments also descending from the Workspace"
- "a Beam requires at least n-1 segments to display correctly" (n = number of Color/Transparency keypoints)
- Width0/Width1 in studs, vary linearly from A0 to A1
- cubic Bezier curve: P0 = A0; P1 = A0 + A0.RightVector*CurveSize0; P2 = A1 - A1.RightVector*CurveSize1; P3 = A1 (sign free)
- TextureMode Wrap/Static: repeats = length/TextureLength; Stretch: repeats TextureLength times
- TextureSpeed: UV cycles per second; positive from A0 to A1
- no Texture: solid line with Color
- LightInfluence 0..1 ("clamped between 0 and 1"); LightEmission 0..1; Brightness 0..10000
- FaceCamera: faces the camera; ZOffset in studs

Trail
- records the attachments' positions every frame and links them to the previous frame's (polygon)
- Lifetime 0.01..20 ("can be set anywhere between 0.01 and 20")
- MinLength: without moving this, no new segment is created; MaxLength 0 = no limit
- WidthScale: NumberSequence 0..1 over the segment's life, multiplies the distance between the attachments
- Color/Transparency over the segment's life
- LightInfluence/LightEmission 0..1; Brightness 0..10000

Highlight
- "Studio only displays 255 simultaneous Highlight instances on the client"; a disabled one also takes a slot
- FillTransparency 0..1; OutlineTransparency 0..1; DepthMode AlwaysOnTop | Occluded; Adornee = target

Decal: image on a face (Face: NormalId) of the parent BasePart; Transparency 0..1; Shiny/Specular obsolete
SpecialMesh: MeshType Brick, Cylinder, FileMesh, Head, Sphere, Wedge, Torso; "The MeshId property of a SpecialMesh can be changed by a Script ... The MeshId property of a MeshPart can not"
ColorCorrectionEffect and BloomEffect: "will only work while Enabled and when parented to Lighting or Workspace.CurrentCamera"
- ColorCorrection.Brightness -1 (black) .. 1 (white); TintColor multiplicative; Saturation -1 = gray
- Bloom.Threshold 0..1; Size in px; Intensity additive
