# receita: circulo_magico
fonte: composição própria; textura pela linguagem do Glint (rays, ring, star, max) · confiança: hipótese
intenção: marca de conjuração no chão que aparece, gira e some; anuncia onde algo vai cair.
camadas:
- core: textura circulo_magico deitada no chão (Speed 0.001, EmissionDirection Top, Orientation VelocityPerpendicular), Lifetime longo (1 a 2 s), RotSpeed baixo (30 a 60) para girar devagar, Size que abre rápido no começo.
- inner: cópia menor girando ao contrário (RotSpeed negativo).
- motes: pontos de luz que sobem do círculo (Rate baixo, Speed 1 a 3).
- glow: PointLight no centro, pouco acima do chão.
linha do tempo: core e inner em 0; motes ligados de 0 a 1; luz sobe em 0,2 s e cai no fim.
variações: Part com Decal (Face Top) no lugar da partícula quando o círculo precisa ficar parado e nítido; cor pela escola de magia.
armadilhas: círculo encostado no chão some (suba 0,1 a 0,2); RotSpeed alto parece serra, não magia.
partida: receitas/circulo_magico_anime.glint.
