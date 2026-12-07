# Pesquisa, plano e análise

Pesquisa: src/config/model.rs define retomada=true; persist/snapshot.rs só guarda
referências de sessão/argv reportadas; persist/restore.rs retorna plano None sem
elas e conserva o shell. integration/targets.rs contém instaladores idempotentes
com escrita protegida para configs. ui/onboarding.rs chama integrações opcionais.
app/agent_resume.rs executa os comandos nativos; não contém escolha de modelo.

Plano aprovado pelo pedido atual:
1. Adicionar session.auto_install_agent_integrations=true; preparar somente
   provedores disponíveis em bootstrap, incluindo após ownership do handoff.
2. Verificar asset/registro SessionStart e transporte, preservar preferências
   por provedor e usar os instaladores existentes. Não mutar durante leitura.
3. Snapshot.last_known_agent opcional; restaurar aviso somente quando esperado e
   sem plano, sem bloquear shell. Renderizar aviso e limpá-lo após binding válido.
4. Testar homes isolados, reparo, idempotência, opt-outs, config inválida, captura
   e restauração/limpeza de aviso; executar revisão/gates locais e publicar main.

Análise: alterações aditivas de configuração/snapshot, sem mudar protocolo binário
ou escolha de conversa. Preferência de uninstall evita contrariar intenção do
usuário em cada boot. Sem heurística de transcript mais recente. Nenhuma mudança
no vault, credenciais ou consentimento externo. Esclarecimentos resolvidos pelo
pedido de corrigir o padrão para todas as instalações. Gates de spec/clarify/
plan/analyze concluídos; implementação autorizada. Validação externa e cobertura
quantitativa dispensadas pela política vigente do Mercury, sem PASS fabricado.
