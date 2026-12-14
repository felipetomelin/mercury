# Roteiro de aceite humano do ditado (PT-BR)

Objetivo: decidir o modelo de transcrição com voz humana, como exige o [ADR 0001](../adr/0001-ditado-local-com-revisao.md). A triagem sintética (Rodada 1 e 2 em [voice-model-triage.md](voice-model-triage.md)) **não** substitui este teste.

## O que gravar

25 frases de prompts de programação, lidas **como você falaria com o agente**. Nada é enviado a lugar nenhum: os arquivos ficam só na sua máquina e podem ser apagados depois do teste.

Como ler os símbolos (é assim que o pós-processador entende):

| Escrito | Diga |
| --- | --- |
| `/` | "barra" |
| `.` em nome de arquivo ou versão | "ponto" |
| `--flag` | "traço traço flag" |
| `-k` | "traço k" |
| `_` | "underscore" |
| `:` | "dois pontos" |
| termos em inglês e nomes (`getUserById`) | fale normalmente, como diria no dia a dia |

Diga cada frase de uma vez, sem corrigir no meio; se errar a leitura, regrave a frase inteira. Silêncio de 1 s antes e depois. Ambiente comum (o seu), microfone que você realmente usaria.

## Frases

1. Rode git status traço traço short e me mostre só os arquivos modificados.
2. Execute cargo test traço traço lib antes de abrir o pull request.
3. Abra o arquivo src barra app barra routes ponto ts e explique o roteamento.
4. Renomeie a função getUserById para findUserById em todo o projeto.
5. Adicione um teste para o parser em crates barra core barra src barra lexer ponto rs.
6. Rode git diff traço traço stat e resuma o que mudou.
7. Corrija o erro na linha 87 do arquivo server ponto py.
8. Crie uma branch chamada fix barra login traço redirect.
9. Instale com npm install traço traço save traço exact zod.
10. Por que a função loadSettings devolve undefined quando o arquivo não existe?
11. Refatore o componente OrderList ponto tsx para usar o hook useOrders.
12. Rode cargo clippy traço traço workspace e corrija os avisos.
13. Aumente o limite de tentativas para 5 na função retryRequest.
14. Leia o CHANGELOG ponto md e liste as mudanças da última versão.
15. Faça o commit com a mensagem feat dois pontos adiciona ditado por voz.
16. Abra docs barra adr barra 0001 traço voz ponto md.
17. Mude a constante DEFAULT_TIMEOUT de 30 para 60.
18. Rode git log traço traço oneline traço n 5 e me mostre o resultado.
19. O endpoint barra api barra v2 barra orders retorna 500 em produção.
20. Escreva um teste de integração para o handler cancelOrder.
21. Rode npm run lint e me diga quais regras falharam.
22. Edite o arquivo tsconfig ponto json e suba o target para ES2022.
23. Rode pytest traço k test underscore checkout e mostre a saída.
24. Resolva os conflitos de merge em src barra main ponto rs mantendo as duas mudanças.
25. Rode docker compose logs traço f api e procure por erros de conexão.

## Arquivos

Salve como `01.wav` … `25.wav` (ou `.m4a`/`.aiff`; o script converte) em uma pasta fora do repositório, por exemplo `~/voice-eval/`. Use o gravador que preferir (Notas de Voz, QuickTime); o Mercury não grava nada neste teste.

## Pontuar

As frases e os literais esperados ficam em `scripts/voice_human_eval_phrases.json`.

```sh
python3 scripts/voice_human_eval_score.py \
  --model <caminho>/ggml-small-q5_1.bin --audio ~/voice-eval/ --out ~/voice-eval/small.json
# com prompt de vocabulário (um texto por arquivo):
python3 scripts/voice_human_eval_score.py --model ... --audio ... --prompt-file vocab.txt
```

Requer `whisper-cli`, `ffmpeg` e `rustc` (o script compila o módulo `src/voice/transcript_text.rs` num filtro temporário). Ele roda 100% local, imprime por frase se os literais foram preservados, e reporta WER e % de literais **antes e depois** do pós-processamento. O veredito usa um limiar *proposto* (≥ 80% dos literais, WER ≤ 0,25, ≥ 20 frases) que o dono do produto deve confirmar ou ajustar antes de fixar o modelo.

Repita para cada modelo candidato com o mesmo conjunto de gravações.
