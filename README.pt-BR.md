<p align="center">
  <img src="assets/mercury/hero.svg" alt="Mercury: Saiba qual agente está esperando. Wordmark e glifo m sobre fundo grafite escuro." width="100%" />
</p>

<p align="center">
  <strong>Saiba qual agente está esperando.</strong><br />
  Um workspace no terminal e IDE web local para Claude Code e Codex: sessões ordenadas por atenção, terminais persistentes, uso das contas, agendamentos guiados e memória Markdown local.
</p>

<p align="center">
  <a href="#imagens">Imagens</a> · <a href="#idiomas">Idiomas</a> ·
  <a href="#instalação">Instalação</a> · <a href="#requisitos-e-plataformas">Requisitos</a> ·
  <a href="#estado">Estado</a> ·
  <a href="#documentação">Documentação</a> · <a href="README.md">English</a>
</p>

<p align="center">
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/built_with-Rust-dea584?style=flat-square" alt="Feito com Rust" /></a>
  <a href="#estado"><img src="https://img.shields.io/badge/vers%C3%A3o-0.10.0-7dd3fc?style=flat-square" alt="Versão 0.10.0" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache_2.0-a5f3d4?style=flat-square" alt="Licença Apache 2.0" /></a>
</p>

## O que é

O Mercury roda sessões do Claude Code e do Codex em um só workspace no terminal.
As sessões continuam rodando quando você desconecta. A lista é ordenada por
atenção: primeiro as que esperam por você (`×`), depois as que terminaram e você
ainda não abriu (`✓`), por último as que seguem trabalhando (`◐`). Uma IDE web
local (`mercury ide`) mostra a mesma lista, com a saída do agente, um composer e
uma fila de mensagens. Uso, agendamentos e conhecimento em Markdown ficam na
mesma janela.

## Imagens

Todas as imagens usam dados fictícios (projetos como `acme-api` e `billing-web`)
e um ambiente isolado e sintético. A interface aparece em inglês (o idioma padrão)
na maioria das imagens, e em PT-BR na aba Usage do terminal e na IDE web
(`usage-pt-br` e `ide-desktop-pt-br`). Veja [Idiomas](#idiomas) e
[como foram geradas](assets/mercury/README.md).

### IDE web

<img src="assets/mercury/ide-desktop.png" alt="IDE web do Mercury no desktop: sessões agrupadas por urgência à esquerda, saída do agente selecionado no centro e detalhes à direita" width="100%" />

Três colunas: sessões por urgência, saída recente do agente selecionado e seus
detalhes. Abrir uma sessão marca a conclusão como vista, na IDE e no terminal.

<img src="assets/mercury/ide-composer.png" alt="Composer da IDE web do Mercury com imagem anexada, caminho de arquivo colado e a aba Fila de mensagens" width="100%" />

O composer aceita anexos (imagens de até 16 MiB, 20 por mensagem) e caminhos
colados. A aba **Fila** lista as mensagens que você enfileirou de propósito para
uma sessão, com pausar, retomar e cancelar.

<img src="assets/mercury/ide-mobile.png" alt="IDE web do Mercury em tela de celular com a lista de sessões agrupada por urgência" width="320" />

A mesma lista funciona em tela estreita.

A IDE em PT-BR, escolhido no seletor EN | PT-BR do cabeçalho:

<img src="assets/mercury/ide-desktop-pt-br.png" alt="IDE web do Mercury em português (PT-BR), com o seletor de idioma EN | PT-BR no cabeçalho" width="100%" />

### Terminal

<img src="assets/mercury/attention.png" alt="Barra lateral do Mercury no terminal com sessões ordenadas por atenção: uma que precisa de você, uma que terminou e não foi vista, duas trabalhando" width="100%" />

O cabeçalho da barra lateral conta cada estado, e a lista segue a mesma ordem.

<img src="assets/mercury/usage-pt-br.png" alt="Aba Usage do Mercury em português (PT-BR), com os planos Claude Enterprise e Codex Business, porcentagem restante e histórico local" width="100%" />

Os limites da conta aparecem separados do histórico local de tokens e custos.
Quando o provedor não informa uma cota, a interface diz isso em vez de inventar um número.

<img src="assets/mercury/crons.png" alt="Formulário de agendamento com dias úteis, fuso horário, próxima execução, executor e botão Revisar" width="100%" />

Escolha agenda e executor, confira o fuso e a próxima execução e revise antes de
salvar.

## Idiomas

A interface vem em inglês por padrão. O PT-BR é suportado como opção:

- **TUI e CLI:** defina `[ui] language = "pt-BR"` no config, ou use a aba
  `language` das configurações. `mercury config language` mostra o idioma
  efetivo.
- **IDE web:** use o seletor EN | PT-BR no cabeçalho, ou abra a URL com
  `?lang=pt-BR`.

Um config antigo, sem a seção `[ui]`, passa a exibir inglês. Os detalhes estão em
[Idioma da interface](docs/dev/i18n.md).

## Instalação

Binários prontos, Homebrew, npm e instalador de uma linha estão **em breve,
após a publicação do release 0.10.0**. Hoje o release existe apenas como
rascunho, então `brew install` e `npm install` ainda não funcionam. O que
funciona agora é compilar a partir do código-fonte:

```sh
git clone https://github.com/felipetomelin/mercury.git
cd mercury
bash scripts/install-local.sh
mercury --version
mercury config check
mercury
```

O instalador compila um binário release com dependências travadas e o vincula em
`~/.local/bin/mercury`, sem `sudo`. A primeira compilação leva vários minutos.
Coloque `~/.local/bin` no `PATH` (o instalador mostra a linha exata).
Atualização, prefixo personalizado, como manter um ambiente de desenvolvimento e
remoção estão em [instalação, atualização e remoção](docs/dev/local-install.md).
O fluxo planejado de release está nas [notas do pipeline de release](docs/dev/release.md).

Depois, com o servidor ativo, abra a IDE web em um segundo terminal:

```sh
mercury ide --open
```

Ela escuta somente em `127.0.0.1` e imprime uma URL com token de sessão.

## Requisitos e plataformas

- Claude Code e/ou Codex CLI, instalados e autenticados separadamente.
- Para compilar: [Rust com rustup](https://rustup.rs/) (versão fixada em
  [`rust-toolchain.toml`](rust-toolchain.toml)) e
  [Zig 0.16.0](https://ziglang.org/download/) no `PATH` (ou `ZIG` definido).

| Plataforma | Situação |
| --- | --- |
| macOS (Apple silicon, Intel) | Alvos de release. Validado localmente em Apple silicon. |
| Linux (x86_64, aarch64) | Alvos de release. Ainda não exercitado em hardware real. |
| Windows | Sem suporte por ora. |

## Estado

Versão 0.10.0, a primeira a ser publicada. Código aberto sob Apache 2.0.
O binário para macOS **não é assinado nem notarizado**, então o Gatekeeper avisa
ao abrir um binário baixado. Compilar a partir do código-fonte evita isso.

O ditado por voz é experimental, vem desligado por padrão e existe somente na
interface de terminal em macOS. Não faz parte da IDE web.

Desconectar preserva os processos enquanto o servidor estiver ativo. Reiniciar o
servidor ou a máquina permite restaurar layout e sessões salvos, mas não os
processos originais. Os limites dependem do que cada conta e CLI informa. Learn e
Knowledge só usam modelos externos após configuração explícita.

## Documentação

- [Guia de Usage, agendamentos e memória](docs/dev/usage-cron-guide.md)
- [Knowledge / Obsidian / GraphRAG](docs/knowledge/README.md) e [aprendizado contínuo](docs/knowledge/continuous-learning.md)
- [Restauração automática de conversas](docs/dev/automatic-session-resume.md)
- [Instalação local](docs/dev/local-install.md) · [Pipeline de release](docs/dev/release.md)
- [Testes da IDE web](src/ide/static/test/README.md)
- [Desenvolvimento e operação avançada](DEVELOPMENT.md)
- [Schema da API](docs/next/api/mercury-api.schema.json)
- [Como contribuir](CONTRIBUTING.md) · [Segurança](SECURITY.md)

## Créditos e licença

O Mercury é um projeto independente baseado no
[herdr v0.9.3](https://github.com/herdrdev/herdr/tree/v0.9.3) e no trabalho de
seus contribuidores. A renderização do terminal usa componentes Ghostty; as
dependências mantêm suas licenças e avisos. O Mercury acrescenta a lista de
sessões por atenção, a IDE web, uso das contas, roteamento, agendamentos guiados,
histórico, conhecimento local e aprendizado contínuo gerenciado a essa base.

[Apache License 2.0](LICENSE) · [Atribuição e modificações](NOTICE)
