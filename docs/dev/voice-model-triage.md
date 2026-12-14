# Triagem de modelos de transcrição (sintética)

Executada em macOS arm64 (Apple M4), `whisper-cli` 1.9.4 com Metal, `-l pt`, 100% local. Corpus de 31 frases e 39 literais (comandos, caminhos, identificadores, números), sintetizado com 4 vozes pt_BR do `say`. É triagem, não aceite com voz humana. Harness, corpus, áudio e pesos ficam fora do git, em `.cache/voice-asr-spike/`.

| Modelo (ggml q5_1, multilíngue) | Tamanho | WER | Literais preservados (estrito) | Latência média | Pico de RAM |
| --- | ---: | ---: | ---: | ---: | ---: |
| tiny | 30,7 MiB | 1,25 | 7,7% | 0,44 s | 191 MiB |
| base | 56,9 MiB | 1,04 | 10,3% | 0,39 s | 252 MiB |
| small | 181 MiB | 0,80 | 15,4% | 0,90 s | 515 MiB |

Conclusão: **nenhum candidato passa** no critério do ADR 0001 (preservar comandos, caminhos e identificadores). O small é o melhor, mas ainda erra o essencial (`getUserById` virou "get user buy it"). O resultado reforça que a transcrição seja revisada antes do envio. O WER é inflado pela voz sintética, então os números orientam a próxima triagem e não decidem o modelo final.

Próximas triagens possíveis: prompt inicial com vocabulário do projeto, conversão de símbolos falados, modelo maior ou não quantizado, e teste com voz humana.

## Rodada 2 (sintética): prompt de vocabulário e símbolos falados

Mesmo corpus, vozes e comando da Rodada 1 (31 frases, 39 literais, 4 vozes `say`), `whisper-cli` 1.9.4, `-l pt`, 4 threads. **Continua sendo triagem sintética, não aceite humano.** Harness em `.cache/voice-asr-spike/v2/` (`run2.py`, `results2.json`; fora do git). O pós-processamento medido é o módulo Rust real `src/voice/transcript_text.rs`, compilado num filtro (`post_bin`), não uma reimplementação.

Duas melhorias, cada uma com e sem a outra:

- **Prompt** (`--prompt`): `genérico` = vocabulário do projeto (git, cargo, npm, pytest, docker compose, pull request, TypeScript, YAML, README, camelCase, "barra", "ponto"…) **sem nenhum literal do corpus**; `vazado` = o genérico + identificadores e arquivos que aparecem no corpus (`getUserById`, `main.py`…). O `vazado` é um **limite otimista**: no uso real o prompt não conhece o que o usuário vai ditar. Só `genérico` é um resultado honesto.
- **Pós-processamento**: conversão de "barra", "ponto", "traço traço", "underscore", "dois pontos", "arroba", "camel case…" etc., conservadora (heurística documentada no cabeçalho do módulo).

Literais: estrito (símbolos exatos) / ignorando símbolos e espaço. WER e literais sobre as 4 vozes juntas.

| Modelo | Prompt | WER bruto | WER pós | Literais estrito bruto → pós | Latência média | Pico RAM |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| tiny-q5_1 | nenhum | 1,25 | 1,25 | 7,7% → 7,7% | 0,36 s | 191 MiB |
| tiny-q5_1 | genérico | 1,04 | 0,99 | 7,7% → 12,8% | 0,29 s | 208 MiB |
| tiny-q5_1 | vazado | 0,91 | 0,88 | 17,9% → 20,5% | 0,36 s | 221 MiB |
| base-q5_1 | nenhum | 1,04 | 1,01 | 10,3% → 12,8% | 0,33 s | 250 MiB |
| base-q5_1 | genérico | 0,86 | 0,82 | 7,7% → 7,7% | 0,31 s | 269 MiB |
| base-q5_1 | vazado | 0,83 | 0,82 | 28,2% → 28,2% | 0,34 s | 282 MiB |
| small-q5_1 | nenhum | 0,80 | 0,78 | 15,4% → 15,4% | 0,85 s | 514 MiB |
| **small-q5_1** | **genérico** | **0,67** | **0,60** | **17,9% → 30,8%** | 0,69 s | 529 MiB |
| small-q5_1 | vazado | 0,72 | 0,69 | 30,8% → 35,9% | 0,75 s | 541 MiB |
| medium-q5_0 | nenhum | 0,69 | 0,68 | 25,6% → 25,6% | 1,93 s | 1,13 GiB |
| medium-q5_0 | genérico | 0,60 | 0,54 | 23,1% → 25,6% | 1,86 s | 1,15 GiB |
| medium-q5_0 | vazado | 0,58 | 0,55 | 43,6% → 46,2% | 1,83 s | 1,16 GiB |

Pós-processador isolado (ASR perfeito, ou seja, o texto ditado por extenso): literais **41% → 100%**, WER 0,19 → 0,00, sem nenhuma falha nos 39 literais. O código converte o que recebe; o limite está no reconhecimento.

Por voz (small, prompt genérico, pós): Luciana WER 0,27 / literais 33%; Eddy 0,75 / 30%; Flo 0,64 / 50%; Reed 0,87 / 0%. Medium genérico: Luciana 0,18 / 22%; Eddy 0,63 / 10%; Flo 0,63 / 50%; Reed 0,87 / 12%. A variação entre vozes (TTS robótico) domina o resultado. Todos os números por voz estão em `results2.json`.

### Leitura honesta

- **Símbolos falados**: ajuda onde o Whisper acerta as palavras vizinhas (small genérico: 17,9% → 30,8%), e é neutro quando não acerta. Não piorou nenhum caso medido e deixa texto comum intacto (testes cobrem "ponto de vista", "barra de rolagem"). Whisper com frequência escreve "traco", "traço," com vírgula ou cola palavras ("traçotrasso"); o módulo trata "traco" e vírgulas entre tokens, mas não adivinha palavras mal reconhecidas.
- **Prompt**: reduziu o WER em todos os modelos (small 0,80 → 0,67; medium 0,69 → 0,60), mas **não** consistentemente os literais: no base o prompt genérico piorou os literais estritos (10,3% → 7,7%). O ganho grande aparece só quando o prompt contém os próprios literais (`vazado`), o que não é realista e não deve ser lido como resultado do produto.
- **Modelo maior**: medium-q5_0 (539 MB, SHA256 `19fea4b3…34220f`, bate com o `x-linked-etag` do Hugging Face; licença MIT, repositório ggerganov/whisper.cpp, Whisper OpenAI MIT) traz só ganho modesto sobre o small nos literais honestos (25,6% vs 30,8% pós com prompt genérico; o small até ficou melhor) e custa ~2,5× de latência e ~2,2× de RAM. Peso apagado do disco depois da medição por não ter sido escolhido.
- **Nada passa**: o melhor resultado honesto (small + prompt genérico + pós) preserva 30,8% dos literais, longe de um critério utilizável (a proposta do roteiro humano é ≥ 80%). O limite otimista (medium + prompt vazado + pós) chega a 46,2%, também insuficiente. Rodada 1 já alertava que o TTS `say` penaliza termos em inglês, então a conclusão **não** é "o small não presta", e sim "a triagem sintética não consegue aceitar nem recusar".

### Recomendação

1. Manter o **small-q5_1** como candidato (menor modelo com melhor relação nesta triagem) com **prompt de vocabulário genérico** e **pós-processamento de símbolos** ligados. O medium não se justifica por ora: ganho não demonstrado, 2,5× de latência, 2× de RAM, ~3× de tamanho de instalador.
2. **Não fixar o modelo** ainda. O ADR exige voz humana: usar `docs/dev/voice-human-eval.md` (25 frases) e `scripts/voice_human_eval_score.py`, comparando small e, se o usuário aceitar o custo, medium, com e sem prompt.
3. Se com voz humana o small ainda ficar abaixo do gate, o caminho é o fluxo de revisão do rascunho (já no ADR), não um modelo maior por padrão.

Limitações: um único corpus pequeno (39 literais, intervalo de confiança largo), TTS pt_BR e não fala humana, uma execução por configuração (a variância do Whisper com prompt não foi medida), medium só na variante q5_0 (não se testou small não quantizado).
