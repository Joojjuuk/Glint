//! Public files must be in English: fails on Portuguese words or accented letters in any git-tracked text file.
//! `GLINT_ENGLISH_ONLY=a,b` limits the check to paths starting with `a` or `b`.

use std::process::Command;

const ACCENTS: &str = "áàâãéêíóôõúüçÁÀÂÃÉÊÍÓÔÕÚÜÇ";

/// Common Portuguese words. Words that are also English (tempo, grade, cores, anterior...) are left out on purpose.
const WORDS: &[&str] = &[
    "abaixo", "abre", "abrir", "acervo", "acha", "achados", "achou", "acima", "acao", "aceita", "aceitas", "aditiva",
    "agora", "ainda", "algum", "alcance", "alfa", "altura", "alvo", "ambiente", "amostra", "ancora", "ancoras", "anel",
    "angulos", "animado", "antes", "ao", "aparece", "apoio", "aponta", "aproxima", "aqui", "arco", "arcos",
    "argumento", "argumentos", "armadilhas", "arq", "arquivo", "arquivos", "arredonda", "aspas", "ativo", "atual",
    "ausente", "avaliar", "avisa", "aviso", "avisos", "azul", "baixa", "baixo", "banco", "barra", "bloco", "bola",
    "borda", "branca", "branco", "brancos", "brilho", "bruta", "cabeca", "cabecalho", "cada", "cai", "caixa",
    "calibrar", "camada", "camadas", "caminho", "campo", "campos", "canto", "cantos", "carregar", "casos", "caudas",
    "celula", "cena", "centro", "centros", "certo", "chama", "chamada", "chao", "chapada", "chave", "chaves",
    "checado", "checagem", "checar", "cheia", "cheio", "choque", "cima", "cinza", "circulo", "classe", "claro",
    "cliente", "codigo", "colunas", "coloridos", "comentario", "como", "comparar", "componente", "comprimento",
    "comunidade", "confere", "conhecidos", "conserto", "construtor", "conta", "conteudo", "contorno", "contraste",
    "copia", "cor", "corpo", "cortado", "corte", "crescente", "cria", "criacao", "criado", "criador", "criados",
    "criar", "cruz", "cura", "curta", "curto", "curva", "custo", "da", "dados", "das", "de", "declarada",
    "declarado", "degrau", "deixa", "dela", "dele", "demais", "densa", "dentro", "depois", "desconhecida",
    "desconhecido", "desenha", "desenhado", "desenhar", "desenho", "desfoque", "desligada", "desligado",
    "deslocamento", "destaque", "destruidas", "deve", "deveria", "devolve", "dia", "diferente", "diferentes",
    "digitos", "direcao", "direita", "disparada", "disso", "distancia", "diz", "dizer", "dois", "dos", "duas",
    "efeito", "efeitos", "eixo", "eixos", "ela", "ele", "eletrico", "emissor", "emitidos", "enquadre", "entra",
    "entrada", "entre", "enunciado", "erra", "errado", "erro", "erros", "escala", "escopo", "escreve", "escrever",
    "escuro", "esfera", "espera", "esperada", "esperado", "esperava", "esquema", "esta", "estado", "estilo",
    "estilos", "estouro", "estrela", "estudo", "evento", "eventos", "exata", "exato", "exemplo", "exemplos",
    "existe", "exporta", "exportado", "exportar", "falha", "falhou", "falso", "falta", "faltam", "fantasma",
    "fagulhas", "faixa", "faisca", "fato", "fator", "fecha", "fechada", "fechar", "feixe", "feixes", "fica",
    "ficam", "ficar", "ficou", "filho", "filhos", "fim", "finito", "fio", "fios", "fitas", "fixa", "fixo", "foi",
    "folga", "folha", "folhas", "fogo", "fonte", "fontes", "fora", "forma", "formada", "formas", "formatar",
    "formato", "frente", "fumaca", "fundo", "furos", "ganha", "gera", "gerador", "gerar", "gerou", "gira", "girado",
    "girar", "giro", "golpe", "graus", "grava", "gravado", "gravar", "gravidade", "grupo", "grupos", "havia",
    "identificador", "igual", "iguais", "imagem", "impacto", "importar", "impressao", "imprimir", "indice",
    "inexistente", "inicio", "instante", "instancias", "intensidade", "interno", "interpola", "intervalo",
    "invalida", "invalido", "inteiro", "isso", "janela", "kmedias", "largura", "leitor", "leitura", "ler", "letras",
    "leva", "lida", "lido", "lidos", "limiar", "limite", "limites", "limpeza", "limpo", "linha", "linhas", "lingua",
    "lista", "livre", "ligada", "ligado", "ligar", "longe", "longo", "lugar", "luz", "luzes", "mais", "maior",
    "malha", "mapa", "marca", "marcas", "marco", "margem", "mas", "matriz", "medida", "medido", "medir", "meia",
    "meio", "menor", "menos", "mensagem", "mesma", "mesmas", "mesmo", "metade", "metrica", "mistura", "modelo",
    "modificador", "modo", "monta", "mostra", "movimento", "muda", "mudam", "mudanca", "multiplica", "mundo", "na",
    "nada", "nao", "nas", "negativo", "nela", "nem", "nenhum", "nenhuma", "nivel", "nome", "nomes", "normalizar",
    "nos", "nova", "novas", "novo", "novos", "numa", "numero", "numeros", "nunca", "nuvem", "objeto", "objetos",
    "obsoleta", "obsoletas", "oficial", "onda", "onde", "ordem", "orientacao", "origem", "ou", "outra", "outro",
    "ouro", "padrao", "pai", "pais", "palavra", "paleta", "parada", "paradas", "parado", "para", "parece", "parte",
    "partes", "particula", "partida", "partir", "passa", "passam", "passar", "passo", "passos", "pasta", "pede",
    "pedido", "pedaco", "pega", "pela", "pelo", "pequeno", "personagem", "perto", "pico", "picos", "pincel",
    "pinta", "plano", "pode", "ponta", "pontas", "ponto", "pontos", "por", "porque", "posicao", "positivo",
    "precisa", "precisam", "prefixo", "preto", "pretos", "primeira", "primeiro", "profundidade", "projetar",
    "projeto", "propriedade", "propriedades", "puro", "quadrada", "quadrado", "quadro", "quadros", "qualquer",
    "quando", "que", "quebra", "queda", "quem", "raio", "raios", "raiz", "rampa", "rastro", "realista", "receita",
    "receitas", "recusa", "rede", "referencia", "regra", "repetida", "repetido", "replicada", "resposta", "resto",
    "resumo", "retangulo", "roda", "rodar", "rotacao", "rotulo", "ruido", "ruim", "saem", "sai", "saida",
    "salvar", "satura", "saturacao", "se", "segmento", "segmentos", "segue", "segundo", "segundos", "sem",
    "semelhanca", "sempre", "ser", "servidor", "silhueta", "simples", "simula", "simulado", "simular", "sinal",
    "sintaxe", "sobe", "sobra", "sobre", "soma", "sombreado", "sorteios", "subefeitos", "subir", "subiu",
    "sufixo", "sugestao", "tabela", "tamanho", "teste", "testes", "teto", "tela", "tem", "ter", "textura",
    "texturas", "texto", "tingida", "tipo", "tipos", "todas", "todos", "topo", "torno", "transparente", "trecho",
    "trechos", "trilha", "troca", "trocado", "trocar", "tubo", "tudo", "ultimo", "um", "uma", "uniao", "uniforme",
    "usada", "usadas", "usados", "uso", "vai", "valida", "validar", "valor", "valores", "variante", "vazia",
    "vazio", "veio", "velocidade", "vem", "vento", "verdade", "verde", "vermelha", "vermelho", "versao", "vetor",
    "vez", "vezes", "vida", "vira", "viram", "virgula", "vizinho",
];

fn portuguese_words(line: &str) -> Vec<String> {
    let mut found = Vec::new();
    for word in line.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        if word.chars().any(|c| ACCENTS.contains(c)) {
            found.push(word.to_string());
            continue;
        }
        // split camelCase: `ErroSintaxe` -> erro, sintaxe
        let mut part = String::new();
        let mut parts = Vec::new();
        for c in word.chars() {
            if c.is_uppercase() && part.chars().last().is_some_and(char::is_lowercase) {
                parts.push(std::mem::take(&mut part));
            }
            part.push(c);
        }
        parts.push(part);
        found.extend(parts.into_iter().map(|p| p.to_lowercase()).filter(|p| WORDS.contains(&p.as_str())));
    }
    found
}

#[test]
fn detects_portuguese() {
    assert_eq!(portuguese_words("fn ler_layer(cab: &str)"), ["ler"]);
    assert_eq!(portuguese_words("struct ErroSintaxe;"), ["erro", "sintaxe"]);
    assert_eq!(portuguese_words("// não existe"), ["não", "existe"]);
    assert!(portuguese_words("let tempo = grade.cores; // reads the file").is_empty());
}

#[test]
fn public_files_are_english() {
    let only: Vec<String> = std::env::var("GLINT_ENGLISH_ONLY")
        .map(|v| v.split(',').map(|s| s.trim().replace('\\', "/")).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let out = Command::new("git").args(["ls-files", "-co", "--exclude-standard"]).output().expect("git ls-files");
    let mut problems = Vec::new();
    for path in String::from_utf8_lossy(&out.stdout).lines() {
        if !only.is_empty() && !only.iter().any(|o| path.starts_with(o.as_str())) {
            continue;
        }
        // LICENSE is the official GPL text; Cargo.lock is generated; this file holds the word list.
        if path == "LICENSE" || path == "Cargo.lock" || path == "tests/english.rs" {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else { continue }; // binary or deleted
        problems.extend(path.split('/').flat_map(portuguese_words).map(|w| format!("{path}: file name: {w}")));
        for (n, line) in text.lines().enumerate() {
            let words = portuguese_words(line);
            if !words.is_empty() {
                problems.push(format!("{path}:{}: {}", n + 1, words.join(", ")));
            }
        }
    }
    let total = problems.len();
    problems.dedup();
    problems.truncate(200);
    assert!(total == 0, "{total} lines with Portuguese (first 200):\n{}", problems.join("\n"));
}
