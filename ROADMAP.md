# Roadmap

O Glint é um programa só (CLI + servidor MCP, em Rust) para qualquer IA criar VFX de Roblox que ela consegue ver
e medir: a IA descreve o efeito num arquivo `.glint`, e o Glint gera as texturas, confere cada propriedade contra
o banco de reflexão do Roblox, desenha a prévia, compara com um vídeo de referência, exporta um modelo pronto e
sobe os assets.

## Pronto

- **Esquema** — `glint spec` e `glint check` com base no banco de reflexão do Roblox.
- **Núcleo** — ParticleEmitter, Attachment, PointLight, camadas, variantes, emit/set/tween.
- **Linguagem de textura** — texturas procedurais (arco, anel, estrela, faísca, círculo, raios, mancha,
  pinceladas) com modificadores (rasgo, furos, varredura, crescimento, fade, estrias, erosão, rampa de cor) e
  validação.
- **Prévia** — folha de quadros e vídeo do efeito simulado.
- **Mais objetos** — Beam, Trail, malha + Decal, Highlight, efeitos de tela, trilha de movimento.
- **Servidor MCP** — os mesmos comandos como ferramentas para a IA.
- **Comparação com vídeo** — `glint run --ref`: tempo, cobertura, cor e mudança de forma, lado a lado.
- **Estilos e receitas** — estilos anime, realista, cartoon e pixel; receitas de slash, impacto, onda de
  choque, projétil, aura, explosão, raio, cura, círculo mágico e linhas de velocidade.
- **Ida e volta com o Roblox** — export `.rbxmx`, `glint import`, `glint assets subir` (Open Cloud).

## Próximo

- **Efeito sólido** — malhas 3D animadas de um estado inicial a um final (anéis, lâminas curvas, cones de onda
  de choque, esferas, espirais), emissores e trails que percorrem o arco do golpe, tremor de câmera e clarão de
  impacto, e malha desenhada na prévia.

## Depois

- README com instalação e guia de uso.
- Arquivo de licença.
- Mais receitas com efeito sólido.
