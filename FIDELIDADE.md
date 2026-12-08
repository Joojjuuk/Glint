# Fidelidade da prévia (PLANO §7)

🟢 medido no Studio · 🟡 aproximado (a calibrar) · 🔴 não simulado

| Propriedade | Estado | Medição |
|---|---|---|
| ParticleEmitter.Drag | 🟢 | 2026-12-08, Studio, place vazio. Speed 20 e Drag 2, emissão para +X: a partícula parou a ~14,4 studs, o mesmo que dá a fórmula da prévia `v·2^(−Drag·t)` (distância v0/(Drag·ln2)). A outra leitura da doc, meia-vida de Drag segundos, daria 57,7 studs e foi descartada. |
| SpreadAngle | 🟡 | ±metade do ângulo em cada eixo |
| Size (largura em studs) | 🟡 | lado do quad = Size |
| Orientation (4 modos) | 🟡 | |
| LightEmission (mistura) | 🟡 | lerp entre normal e aditiva |
| PointLight no chão | 🟡 | brilho linear até Range |
| Qualidade gráfica baixa / celular | 🔴 | |
