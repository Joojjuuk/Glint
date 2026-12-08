# receita: aura
fonte: composição própria a partir dos princípios (sub-effects, dominant-color) · confiança: hipótese
intenção: energia contínua em volta do corpo enquanto um estado dura (carga, buff).
camadas:
- core: chamas subindo (textura nuvem ou vento) com Rate contínuo 20 a 40, EmissionDirection Top, Speed 2 a 4, Lifetime 0.5 a 0.9, Size que encolhe, LockedToPart = true para seguir o corpo.
- sparks: poucas fagulhas subindo (Rate 6 a 10, Speed 4 a 8, Acceleration para cima).
- glow: PointLight fraca e constante na cor dominante.
linha do tempo: `set` Enabled = true no início e false no fim do estado; nada de emit.
variações: shape Cylinder na Part emissora para aura em volta do corpo; trocar a cor por estado (carga azul, fúria vermelha).
armadilhas: Rate alto demais vira névoa e esconde o personagem; aura com LightEmission 1 e Brightness alto estoura em branco.
partida: recipes/aura_anime.glint.
