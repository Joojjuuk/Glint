# Fatos da doc oficial para o marco 2 (get_roblox_docs, last_updated 2026-12-07)

Beam
- "a beam must be a descendant of the Workspace with its Attachment0 and Attachment1 properties set to Attachments also descending from the Workspace"
- "a Beam requires at least n-1 segments to display correctly" (n = pontos de Color/Transparency)
- Width0/Width1 em studs, variam linearmente de A0 a A1
- curva bézier cúbica: P0 = A0; P1 = A0 + A0.RightVector*CurveSize0; P2 = A1 - A1.RightVector*CurveSize1; P3 = A1 (sinal livre)
- TextureMode Wrap/Static: repetições = comprimento/TextureLength; Stretch: repete TextureLength vezes
- TextureSpeed: ciclos de UV por segundo; positivo de A0 para A1
- sem Texture: linha sólida com Color
- LightInfluence 0..1 ("clamped between 0 and 1"); LightEmission 0..1; Brightness 0..10000
- FaceCamera: encara a câmera; ZOffset em studs

Trail
- grava as posições dos attachments a cada quadro e liga com as do quadro anterior (polígono)
- Lifetime 0.01..20 ("can be set anywhere between 0.01 and 20")
- MinLength: sem mover isso, não cria segmento novo; MaxLength 0 = sem limite
- WidthScale: NumberSequence 0..1 pela vida do segmento, multiplica a distância entre os attachments
- Color/Transparency pela vida do segmento
- LightInfluence/LightEmission 0..1; Brightness 0..10000

Highlight
- "Studio only displays 255 simultaneous Highlight instances on the client"; desligado também ocupa vaga
- FillTransparency 0..1; OutlineTransparency 0..1; DepthMode AlwaysOnTop | Occluded; Adornee = alvo

Decal: imagem numa face (Face: NormalId) da BasePart pai; Transparency 0..1; Shiny/Specular obsoletas
SpecialMesh: MeshType Brick, Cylinder, FileMesh, Head, Sphere, Wedge, Torso; "The MeshId property of a SpecialMesh can be changed by a Script ... The MeshId property of a MeshPart can not"
ColorCorrectionEffect e BloomEffect: "will only work while Enabled and when parented to Lighting or Workspace.CurrentCamera"
- ColorCorrection.Brightness -1 (preto) .. 1 (branco); TintColor multiplicativo; Saturation -1 = cinza
- Bloom.Threshold 0..1; Size em px; Intensity aditiva
