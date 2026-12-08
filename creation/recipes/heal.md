# receita: heal
fonte: composição própria a partir dos princípios (dominant-color, sub-effects) · confiança: hipótese
intenção: recuperar vida: sobe, é suave e verde (ou dourado), lê "bom" sem violência.
camadas:
- core: cruzes/brilhos (textura cruz_cura) que sobem devagar em volta do corpo (Speed 2 a 4, SpreadAngle largo, Lifetime 0.8 a 1.2), crescem e somem.
- ring: anel deitado no chão sob os pés, que abre devagar (0.6 s).
- glow: Highlight no personagem com FillTransparency 0.7 → 1 e PointLight suave.
linha do tempo: ring e glow em 0; core em 0 e 0.15 (duas levas).
variações: cura em área (ring maior, core espalhado); dourado para buff, verde para cura.
armadilhas: tempo curto demais parece golpe; Highlight sem tween de FillTransparency fica ligado.
partida: recipes/heal_cartoon.glint.
