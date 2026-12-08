# receita: lightning
fonte: composição própria; Beam e Attachment da doc oficial (data/doc_m2.md) · confiança: hipótese
intenção: descarga elétrica instantânea entre dois pontos, em zigue-zague, que pisca e some.
camadas:
- core: 3 a 5 Beams em sequência entre attachments em zigue-zague (cada Beam liga dois pontos vizinhos), Width 0.3 a 0.6, sem textura (linha sólida) ou textura fina, LightEmission 1.
- glow: cópia mais larga (Width 1.2) e transparente dos mesmos Beams.
- sparks: fagulhas nos dois pontos finais.
- flash: PointLight forte e curtíssima.
linha do tempo: Beams ligados em 0 (Enabled = true), desligados em 0.08, religados em 0.12 e desligados em 0.18 (pisca 2 vezes).
variações: mude os pontos do zigue-zague a cada piscada (set Position); raio do céu: primeiro ponto bem alto.
armadilhas: Segments alto não deixa a linha quebrada (Beam é curva suave): o zigue-zague vem de vários Beams, não de um.
partida: recipes/lightning_anime.glint.
