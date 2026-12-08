# receita: explosao
fonte: composição própria a partir dos princípios (pico-primeiro-quarto, clarao-corte-seco, subefeitos) · confiança: hipótese
intenção: estouro grande com bola de fogo, onda e fumaça que fica.
camadas:
- flash: estouro (textura estouro) enorme e curto (0.1 a 0.15 s), branco.
- core: bola (textura nuvem) laranja que cresce rápido e escurece (ColorSequence de amarelo a vermelho escuro), Lifetime 0.4 a 0.6.
- ring: onda de choque deitada no chão (ver receita onda_de_choque).
- debris: fagulhas e pedaços (faisca) com Speed 30 a 60, Acceleration (0, -40, 0), Drag 2.
- smoke: fumaça cinza que sobe devagar e fica 1 a 2 s.
- light: PointLight forte que cai em 0,3 s.
linha do tempo: flash, core, ring, debris e light em 0; smoke em 0.05.
variações: explosão mágica (troque fumaça por brilhos e o laranja pela cor do poder); explosão no ar (sem ring).
armadilhas: fumaça LightEmission 1 vira bola branca; pedaços sem Acceleration flutuam; flash longo cansa o olho.
partida: receitas/explosao_realista.glint.
