# Revisão consolidada — 2026-12-07

Escopo: configuração, instalação/saúde das integrações, bootstrap/handoff,
snapshot/restauração, aviso renderizado, isolamento dos testes e CI.

## Correções decorrentes da revisão

- Preparação somente após adquirir o socket do servidor; um segundo processo
  rejeitado não deve alterar configurações de integração.
- Preparação Claude preserva a statusline; instalação explícita mantém o fluxo
  completo anterior. Hooks e opções não gerenciados são conservados.
- Saúde Codex exige registro SessionStart e `features.hooks=true`. Remover ou
  desabilitar esse requisito provoca reparo. TOML inválido não é reescrito.
- Uninstall registra preferência persistente; install bem-sucedido a remove.
  Opções de sessão falsas evitam a preparação no boot.
- Assets não gerenciados, symlinks de assets e hardlinks inseguros são recusados.
  Configurações usam o escritor protegido existente. Diagnóstico remove controles
  e limita tamanho. Erro TOML não expõe trechos da configuração no diagnóstico
  nem no log; teste usa conteúdo privado sintético para verificar a redação.
  Não há nova dependência ou execução de modelo na preparação.
- Último agente é evidência opcional; não se inventa ID ou escolhe transcript.
  Warning não bloqueia o shell; apenas o aviso de ID ausente é limpo no binding.
- Homes temporários isolam os testes de integração das configurações pessoais.
  Teste com reinício encerra somente seu PID registrado. Fecha o master PTY antes
  do wait no macOS e espera conexão aceita, não existência de socket obsoleto.
- Teste do Histórico espera a linha do resultado antes de confirmar abertura,
  evitando confundir texto digitado com resultado assíncrono disponível.
- O smoke de cold restart espera uma resposta da aplicação antes de consultar
  os hooks: o listener API é adquirido antes da preparação e não garante boot
  concluído. O fixture expõe apenas o Python do PATH do host no bin temporário,
  sem presumir /usr/bin/python3 ou disponibilizar CLIs reais de agentes.
- CI Linux expôs fixtures do revisor Learn que imprimiam e encerravam sem
  consumir stdin. O simulador agora drena a entrada antes da resposta/saída
  excessiva, evitando corrida com a escrita assíncrona. As verificações de custo,
  alvo e limite de saída permanecem; erros inesperados passam a ser impressos.
  Revisão complementar restrita ao harness, sem alteração do revisor de produção.
- Uma repetição Linux confirmou `Reviewer(Io(BrokenPipe))` em outro fixture do
  pipeline. A mesma correção foi aplicada aos helpers restantes em pipeline.rs e
  review.rs; todos os simuladores Learn que respondem agora consomem o prompt.

## Segurança e limites

Nenhum achado BLOCKER/HIGH identificado na revisão local deste escopo. Nenhum
segredo, caminho pessoal fixo, instalação de CLI ou alteração de autenticação.
Preparação automática altera configuração local de integração por padrão,
conforme spec aprovada; opt-outs são documentados. Overrides de projeto/plugins,
permissões, dependências do transporte e CLIs incompatíveis podem impedir hooks.

SonarQube, Veracode, Wiz e cobertura quantitativa: dispensados/não executados
pela política vigente de CLAUDE.md e da constituição, decisão de 2026-10-29.
Não se declara PASS desses serviços. Evidências locais e limites de plataforma
ficam em validation.md; não se afirma reprodução na máquina do outro usuário.
