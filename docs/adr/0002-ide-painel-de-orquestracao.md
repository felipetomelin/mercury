# IDE do Mercury como painel de orquestração

A IDE do Mercury é um painel de orquestração de agentes, não um editor de código. Ela mostra sessões e o estado de atenção de cada agente, e recebe prompts com anexos e voz; edição de código fica nas ferramentas do usuário. A primeira versão não tem terminal embutido: para interagir com o terminal de um agente, o usuário abre o painel no terminal do Mercury. Aceitamos essa limitação porque a API JSON não expõe stream de terminal, e criá-lo é o maior custo isolado da IDE.

CLI e IDE derivam os mesmos três estados de atenção dos campos existentes da API (`agent_status`, `completion_seq`): **precisa de você** (agente bloqueado), **trabalhando sozinho** e **terminou e ainda não foi visto**. Uma conclusão é sinalizada uma vez, por `completion_seq`, e não por `Done`, que desaparece só com o foco.

Do agent management do `nightly-labs/openbot` adotamos apenas a fila de mensagens com pausa e cancelamento e o perfil de agente. Ficam de fora o acesso total sem aprovação e a criação de agentes por prompt, que contradizem a revisão explícita do ADR 0001. O projeto tem licença PolyForm Noncommercial: é referência de ideia, não de código.

A escolha de stack (web local, Tauri ou outra) fica para uma decisão própria, depois que a API necessária existir.
