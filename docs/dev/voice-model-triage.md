# Triagem de modelos de transcrição (sintética)

Executada em macOS arm64 (Apple M4), `whisper-cli` 1.9.4 com Metal, `-l pt`, 100% local. Corpus de 31 frases e 39 literais (comandos, caminhos, identificadores, números), sintetizado com 4 vozes pt_BR do `say`. É triagem, não aceite com voz humana. Harness, corpus, áudio e pesos ficam fora do git, em `.cache/voice-asr-spike/`.

| Modelo (ggml q5_1, multilíngue) | Tamanho | WER | Literais preservados (estrito) | Latência média | Pico de RAM |
| --- | ---: | ---: | ---: | ---: | ---: |
| tiny | 30,7 MiB | 1,25 | 7,7% | 0,44 s | 191 MiB |
| base | 56,9 MiB | 1,04 | 10,3% | 0,39 s | 252 MiB |
| small | 181 MiB | 0,80 | 15,4% | 0,90 s | 515 MiB |

Conclusão: **nenhum candidato passa** no critério do ADR 0001 (preservar comandos, caminhos e identificadores). O small é o melhor, mas ainda erra o essencial (`getUserById` virou "get user buy it"). O resultado reforça que a transcrição seja revisada antes do envio. O WER é inflado pela voz sintética, então os números orientam a próxima triagem e não decidem o modelo final.

Próximas triagens possíveis: prompt inicial com vocabulário do projeto, conversão de símbolos falados, modelo maior ou não quantizado, e teste com voz humana.
