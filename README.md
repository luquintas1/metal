**Português** · [English](README.en.md)

# Metal

Uma área de trabalho nova para o Windows, em um programa só: barra no topo, dock, busca, notificações e janelas que se organizam sozinhas.
Feito em Rust com o [Rune](https://github.com/anomalyco/rune), o framework do OpenCode.

![A barra e a configuração](docs/metal.png)

> **In English:** Metal is an open source desktop shell for Windows 10 and 11, in a single program: top bar, dock, search, notifications,
> quick settings and automatic window tiling. No telemetry. The interface is in English and in Portuguese, and so is this page: [README.en.md](README.en.md).

A interface toda está em português e em inglês. O metal começa no idioma do Windows, e dá para escolher outro no `/config`, **Geral**, **Idioma / Language**. Muda na hora.

## Instalar

Baixe o `metal-...-setup.exe` da [última versão](https://github.com/luquintas1/metal/releases/latest) e abra. Precisa do Windows 10 (2004) ou 11, de 64 bits.
Não pede administrador: instala só para você.

**O instalador ainda não é assinado.** O Windows mostra "O Windows protegeu o computador": clique em **Mais informações** e em **Executar assim mesmo**.
Para conferir o arquivo antes, compare com o `SHA256SUMS.txt` da mesma página:

```powershell
Get-FileHash metal-0.3.0-setup.exe
```

Enquanto está aberto, o metal esconde a barra de tarefas, organiza as janelas, usa atalhos com `Alt` e mostra as notificações no lugar do Windows.
Tudo volta quando ele fecha: `Alt-Espaço` e `/sair`. A busca, a organização das janelas e as notificações se ajustam no `/config`.

### Atualizar

O metal se atualiza sozinho, sem perguntar: ao abrir, ele olha se há versão nova, baixa o instalador da release, confere o SHA-256 que o GitHub informa, instala e
já abre a nova. Se ela sair com o metal aberto, ele só baixa, e instala na próxima vez que abrir. A barra mostra `↑` e o número dela: um clique atualiza na hora.
O que mudou em cada uma está no `/config`, **Atualização**. Para ficar na versão que você tem: desligue **Atualizar sozinho**, no mesmo lugar. A 0.1.1 e as anteriores ainda não têm isso: instale a nova por cima.

Para remover: Configurações do Windows, Aplicativos, Metal. Os seus ajustes ficam em `%LOCALAPPDATA%\Metal`; apague a pasta se não quiser guardar.

### Neovim completo

O instalador tem a opção **Instalar também o Neovim completo**, que vem desmarcada. Ela baixa uns 250 MB, ocupa uns 900 MB, e traz:

- O [Neovim](https://neovim.io) e o [Neovide](https://neovide.dev), com as cores do metal, que mudam junto com o `/config`
- Autocomplete e erros em TypeScript, React, Tailwind, ESLint, PHP, CSS, HTML e JSON, e em Rust se você tiver o rust-analyzer
- Terminal, painel para o Claude ou o Codex, git, consultas ao banco, depurador, diagramas mermaid e prévia de imagens

Abra com `/nvim` ou por **Neovim do Metal**, no menu Iniciar. `Espaço ?` mostra todos os atalhos.
O Neovim que você já tiver não muda: a config deste fica em `%LOCALAPPDATA%\metal-nvim`. O que você mudar nela fica, também quando o metal é removido.
Quando o metal se atualiza sozinho, o Neovim continua como está. Para atualizar ele também, ou se faltou internet no meio, rode o instalador da última versão: ele só baixa o que falta.

### O que não vem junto


- `/yt` toca no [mpv](https://mpv.io) com o [yt-dlp](https://github.com/yt-dlp/yt-dlp), se estiverem no `PATH` ou em `%USERPROFILE%\tools`. Sem eles, o vídeo abre no navegador
- `/stremio` também toca no mpv. Os vídeos por torrent precisam do [Stremio](https://www.stremio.com) instalado: o metal usa o servidor dele, sem abrir a janela
- `/nvim` usa o Neovim do instalador, ou o [Neovide](https://neovide.dev) que estiver no `PATH` ou em `%USERPROFILE%\tools`. Sem nenhum, o comando não aparece
- `/sp`, do Spotify, usa um tocador à parte que ainda não é publicado. Sem ele, os comandos e a aba do Spotify não aparecem

## O que tem

| Onde | O que faz |
| --- | --- |
| `Alt-Espaço` ou o logo | Abre o spotlight: apps, janelas, configurações do Windows, arquivos, contas e `/comandos` |
| `gerenciador de tarefas` no spotlight | Abre as ferramentas, as páginas das Configurações e o Painel de Controle do Windows. Vale o nome em português ou em inglês, em qualquer idioma do Windows, e também o que se quer mudar: `resolução`, `modo escuro`, `desinstalar`, `regedit` |
| `10 pol em cm` no spotlight | Converte medidas, moedas e horários, e `Enter` copia o resultado. Veja [Conversões](#conversões) |
| `Alt-Espaço` e depois `Alt-4` | O histórico do que você copiou: textos, imagens e arquivos. `Enter` cola na janela em que você estava. Veja [Área de transferência](#área-de-transferência) |
| `/yt lofi` no spotlight | Lista os vídeos do YouTube com miniaturas. `Enter` toca no mpv |
| `/sp tim maia` no spotlight | Lista as músicas do Spotify. `Enter` toca sem abrir o Spotify, e a ilha mostra a música. Depois dela vêm outras parecidas |
| `/stremio matrix` no spotlight | Busca filmes e séries. `Enter` entra na temporada, no episódio e nos vídeos dos seus addons, e toca no mpv com legenda em português (em inglês, com o metal em inglês). `Esc` volta. Sem nada depois, mostra o que você estava vendo e o que está em alta. Veja [Stremio](#stremio) |
| `/nvim metal` no spotlight | Abre um projeto no Neovim, pelo [Neovide](https://neovide.dev). Os projetos são as pastas com `.git`, e as mexidas por último vêm antes. Também acha as outras pastas pelo nome |
| `/twitter` no spotlight | Abre o X em uma janela própria, sem abas, pelo navegador padrão. Se já estiver aberta, vai até ela |
| `/timer 10` no spotlight | Conta o tempo na ilha. Aceita `1h30`, `90s`. Com `0`, para |
| `/processos` no spotlight | Lista os programas abertos, com o processador e a memória de cada um. O que vem depois filtra: `/processos chrome`. `Enter` duas vezes fecha. Veja [Processos](#processos) |
| `/config` no spotlight | **Cores**: a cor de destaque, o tema e uma cor própria para a barra, o dock e a ilha, prontas ou em um controle de matiz e tom. **Letra**: qualquer fonte instalada, e o tamanho. **Movimento**: o metal que flui, o ponteiro e as animações das janelas. **Janelas**: se o metal organiza as janelas, cantos, espaço entre elas e opacidade das sem foco. **Barra e ilha**: o que aparece no alto da tela. **Mixer**: o estilo. **Geral**: o idioma e se guarda o que é copiado. **Atualização**: a versão. **Dock**: posição (embaixo ou à direita), tamanho dos ícones, ampliação, esconder sozinha e lixeira. **Atalhos**: as teclas das janelas. As seções ficam à esquerda, e qualquer letra começa uma busca nelas. Tudo muda na hora |
| `Alt-Shift-s` | Foto da tela. Ela congela em todos os monitores: arraste para uma área, clique para a janela embaixo do mouse, ou `Enter` (ou espaço) para o monitor inteiro. Ao soltar já está copiada. Uma lupa mostra o tamanho e a borda exata. `T` troca para copiar o texto da área em vez da imagem, e `T` de novo volta. Quem lê é o Windows, neste computador, nos idiomas instalados nele: letras pequenas podem sair com erros, como `1` por `l`. `Esc` ou o botão direito cancela. Um clique no aviso que aparece salva na pasta Capturas de Tela, das suas Imagens, e abre. Vale também sem organizar as janelas. Para trocar as teclas: `/config`, **Atalhos** |
| `Alt-Shift-g` | Grava a tela. Escolha como na foto: arraste, clique em uma janela, ou `Enter` para o monitor. A barra mostra o ponto vermelho e o tempo quando já está gravando. As mesmas teclas, ou um clique ali, param. O MP4 fica em Vídeos, na pasta Gravações de tela, e já copiado para colar em uma conversa. Vai com o som do computador. `Alt-Shift-m` grava com o microfone também |
| `/janelas` no spotlight | Liga ou desliga a organização automática das janelas. Veja [Janelas](#janelas) |
| `/spotify` no spotlight | Abre a aba **Spotify** do `/config`: o Soloist, a chave da API (com o link para gerar) e a sua conta. A chave vai direto para o Soloist, que a guarda em `%LOCALAPPDATA%\metal`: o metal não guarda |
| `metal.` | A logo, em letras de luz com um rastro 3D, e o ponto é um giroscópio como o da hora. Balança com o mouse em cima, e um clique abre o spotlight |
| O giroscópio, ao lado da hora | Em 3D: o anel de fora acende com os minutos, o de dentro com as horas |
| Ilha, no relógio | Cresce com a música (capa, tempo e nome), o volume, o timer e o que acabou de mudar. Com o mouse em cima, ou um clique, abre o player, o calendário e o timer. Desliga no `/config` |
| Letra da música | O balão ao lado do nome da música, na ilha aberta, mostra a letra embaixo do player. A linha de agora fica no meio e anda com a música. A roda do mouse lê adiante, e um pouco depois ela volta. Um clique em uma linha leva a música até ela, se o player deixar. Quando não se sabe o tempo de cada linha, mostra a letra parada, e avisa. Desliga no `/config`, **Barra e ilha**, **Letras das músicas** |
| Notificações | As de todos os programas aparecem embaixo da barra, à direita, no lugar das do Windows. Clique: vai até o programa. `×`: dispensa. Com o mouse em cima, esperam. As que têm campo de resposta ou botões são respondidas ali mesmo. Desliga no `/config` |
| Notificações antigas | `Alt-N`, `Win-A` ou o sino da barra. Veja [Notificações](#notificações) |
| Números | Workspaces |
| Anéis | Processador, memória e bateria (em quem tem). O anel enche conforme o número. Muda de cor com o processador ou a memória acima de 80%, ou com a bateria acabando. O raio: carregando. Clique no do processador ou no da memória: abre os [processos](#processos), do que mais usa para o que menos usa |
| Ilha da rede e do volume | Ícone, barra e números de cada um. Os da rede são o tempo de resposta e o que está baixando (`↓`) e enviando (`↑`) por segundo |
| Globo `23ms` | A qualidade da internet. O número é o tempo de resposta, e a barra junta isso com o quanto ele varia e o que se perde no caminho. Mede a cada 5 segundos, com um `ping` para 1.1.1.1. Se nada volta, vira `caiu`. Onde a rede não deixa medir, ou com a medição desligada no `/config`, aparece `ok`. Sem internet, vira `SEM INTERNET`, `DESCONECTADO` ou `ENTRAR NA REDE` (quando a rede pede login no navegador). Clique, ou `/rede` no spotlight: abre o [painel rápido](#painel-rápido) |
| Volume | Clique: mixer, com o volume de cada programa. Roda do mouse: volume. Botão direito: mudo |
| Microfone e câmera | Só aparecem enquanto algum programa usa um deles, com o nome dele. Clique no microfone: silencia, e o ícone fica riscado; outro clique liga de novo. Clique na câmera ou no nome: abre o painel com [quem está usando](#microfone-e-câmera). Desliga no `/config`, **Barra e ilha** |
| `⏻` | Bloquear, suspender, sair da conta, reiniciar ou desligar. O que fecha programas pede de novo |
| Abertura | Ao abrir, o ponto do logo aparece grande no meio da tela: um planeta de metal que esquenta como ferro-gusa, derrete, escorre e esfria como `metal.`. Não tem fundo, e o mouse passa por ela. Depois vêm a barra, o dock e a ilha. O metal carrega enquanto isso. Não aparece se um jogo estiver em tela cheia, nem com as animações do Windows desligadas. Desliga em `/config`, **Movimento**, **Animação ao abrir** |
| Troca de workspace | O monitor vira um bloco de metal: recua, gira e volta com o outro workspace na face ao lado. Um número maior vem da direita, e um menor, da esquerda. Só gira o monitor que trocou, e as janelas já estão no lugar quando ele para. Não aparece em jogos, nem com as animações do Windows desligadas. Precisa do Windows 10 2004 ou mais novo. Desliga em `/config`, **Movimento**, **Cubo ao trocar de workspace** |
| `Alt-Tab` | Um toque volta à última janela. Segurando o `Alt`, as janelas saem do lugar e pousam em uma grade, com a imagem ao vivo, o programa e o número do workspace de cada uma, e uma gota de metal líquido corre até a escolhida. `Tab` e `Shift-Tab` ou as setas escolhem; o que se digita busca pelo programa, pelo título ou pelo workspace; soltar o `Alt`, `Enter` ou um clique vai até ela, e `Esc` desiste. Em `/config`, **Movimento**, **Alt-Tab**, também pode ser uma fita no meio da tela, ou o do Windows. Com um programa de administrador na frente, é sempre o do Windows |
| Ponteiro do mouse | Também de metal líquido, na cor de destaque, se você ligar **Ponteiro de metal** em `/config`, **Movimento**. A seta derrete e vira a mão em cima de um link, e volta. Enquanto algo carrega, é o ponto do logo: um planetinha com o anel girando. Sem **Metal em movimento**, a seta e a mão trocam na hora. Segue o tamanho do ponteiro do Windows. Programas que desenham o próprio ponteiro ficam com o deles. Os do Windows voltam quando o metal fecha, também se ele cair |
| Teclas na tela | O keycaster: mostra em um canto da tela as últimas teclas que você apertou, cada uma de metal líquido na cor de destaque. Para gravar ou apresentar. Vem desligado: ligue com `/teclas` no spotlight ou em `/config`, **Teclas**, onde também se escolhe o canto, o tamanho, por quanto tempo ficam, quantas linhas de histórico e se mostra só os atalhos. Fica no monitor principal, o mouse passa por ele, e repetir conta: `Ctrl Z ×3`. Nada é guardado em arquivo. O que você digita em um campo de senha não aparece, se o programa avisar o Windows que é uma senha: nem todos avisam, o terminal por exemplo não |
| Acentos ao segurar a letra | Como no Mac: segure o `a` e aparecem `á ã à â ª ä å æ` em cima do texto, cada um com um número, na ordem do Mac em português. O número troca a letra; `←` `→` e `Enter` também. `Esc` ou continuar digitando deixa a letra como estava. Vale para `a e i o u c n`, e com `Shift` vêm as maiúsculas. Vem desligado: ligue com `/acentos` no spotlight ou em `/config`, **Teclas**. Ligado, essas letras não se repetem onde se escreve texto. Em jogos, em campos de senha e em programas que não dizem ao Windows onde está o texto, como o Neovide, a tecla continua repetindo |
| Legenda ao vivo | Escreve na tela o que você fala enquanto fala, em letras de metal líquido, e a tradução embaixo. Ligue e desligue com `Alt-Shift-t`, com `/legenda` no spotlight ou em `/config`, **Legenda**, onde também se escolhe o idioma da fala e o da tradução, o tamanho, e se ela ouve o microfone ou o som do computador, para um vídeo ou uma reunião. Vem desligada, e sempre desligada quando o metal abre. Tudo roda neste computador. Os modelos não vêm com o metal: veja [Legenda](#legenda) |
| `▴` | Mostra a barra do Windows, com os ícones perto do relógio |
| Janelas de metal líquido | Ao minimizar pelo botão da janela, pelo dock ou por `Alt+M`, a janela derrete e escorre para o ícone dela no dock. Pelo dock, volta do mesmo jeito. Ao maximizar pelo botão ou por `Alt+T`, e em tela cheia por `Alt+F`, ela estica até o tamanho novo. `Win+↓`, `Win+D`, F11 e o duplo clique no título continuam com a animação do Windows. Desliga em `/config`, **Movimento** |
| Janelas deslizando | Quando as janelas mudam de lugar ou de tamanho (uma abre, fecha, flutua, ou um atalho a move), elas deslizam até lá em vez de pular. O que desliza é o que o Windows mostra delas, ao vivo, e as de verdade já estão no lugar: o clique vai para a certa. Desligue em `/config`, **Movimento**, **Janelas deslizando**. Também fica desligado quando as animações do Windows estão desligadas |
| Botões de metal | Os três botões da janela em foco viram gotas de metal líquido na cor de destaque. Com o mouse em cima a gota cresce, e a de fechar fica vermelha. O clique passa para o botão de verdade. Vem desligado: ligue em `/config`, **Movimento**, **Botões de metal**. Programas que desenham os seus e não dizem ao Windows onde estão ficam com os deles |
| Dock | Clique: abre, volta à última janela usada, passa para a próxima ou minimiza. Botão do meio: abre outra. Botão direito: lista as janelas, abre outra, fixa no dock ou fecha |

O dock cobre a lateral toda, na cor da barra e emendado nela por um canto redondo, com metal líquido na borda e em volta do ícone em foco. Os ícones crescem
sob o mouse e mostram o nome, cada ponto é uma janela aberta, e o ícone pula enquanto o programa abre. Quando esconde sozinha, ela volta
com o mouse na borda da tela. Embaixo, ela dá lugar à barra do Windows quando o `▴` mostra a barra.

No dock vêm primeiro os programas fixados na barra do Windows, depois os abertos. O que se fixa ou tira pelo botão direito vale só para o
metal e fica no `metal-dock.json`. No menu, `↑↓` escolhe, `Enter` abre e `Delete` fecha a janela.
Os ajustes do `/config` ficam no `metal.json`, e a cor, os cantos, o espaço e a opacidade no `appearance.json`. Pelo teclado: `↑↓` escolhe, `←→` muda.
Os temas são OpenCode, Frosted, Preto, Tokyo Night, Catppuccin, Rosé Pine, Gruvbox, Nord, Rosa, Cereja, Algodão-doce e Claro. Valem só para o metal, e cada um usa a cor escolhida.
Sobre uma cor clara, as letras e a cor de destaque escurecem sozinhas até dar para ler.
No Frosted, o spotlight e os painéis são de vidro fosco: borram uma foto da tela tirada ao abrir, então o que se mexe atrás fica parado.
Na barra e no dock, que não têm nada atrás, o vidro tem só uma luz com a cor escolhida.
As animações param quando o Windows está configurado para não mostrar animações. Os tempos ficam em `src/look.rs`.

A janela em foco ganha uma borda de metal líquido, e todas ganham cantos redondos. No Windows 10 isso é desenhado por cima
delas, em janelas pequenas que deixam o clique passar.

Para sair, `/sair` no spotlight. A barra do Windows volta sozinha, também se o programa cair. Se um dia não voltar:

```powershell
& "$env:LOCALAPPDATA\Programs\Metal\metal.exe" --restore
```

Os comandos valem com os nomes dos dois idiomas, qualquer que seja o da interface: `/processos` e `/processes`, `/sair` e `/quit`. A lista mostra os do seu.

## Jogos e tela cheia

Com um jogo, um vídeo ou um slide em tela cheia, a barra, o dock, a ilha e as notificações somem daquele monitor, e voltam quando ele fecha ou sai da
frente. No outro monitor tudo continua, e usar o outro não traz nada para cima do jogo.

Enquanto um jogo está na frente, os atalhos do metal também ficam com ele, inclusive o `Alt-Espaço`. Para sair, `Alt-Tab`, que ali é o do Windows. Em um navegador ou player
em tela cheia, os atalhos continuam valendo.

## Painel rápido

- **Internet**: se funciona, por onde (cabo, Wi-Fi ou outra), a velocidade de agora, a qualidade (o tempo de resposta e o que se perdeu no último minuto), o endereço deste PC e o roteador
- **Wi-Fi**: liga, desliga e lista as três primeiras redes. Um clique em uma salva entra nela. Uma nova abre os ajustes do Windows, que pede a senha
- **Bluetooth**: liga, desliga e mostra o que está conectado. Para parear, um clique no nome abre os ajustes do Windows
- O volume, e os interruptores: janelas, notificações, esconder o dock e a barra do Windows

Wi-Fi e Bluetooth só aparecem em quem tem. Quem diz se há internet é o Windows.

## Microfone e câmera

O Windows anota quando cada programa começa e para de usar os dois, e o metal lê isso. No painel, um clique em um programa vai até a janela dele.

- **Silenciar** vale para todos os microfones ligados ao computador, porque um programa pode usar qualquer um. Um fone que chega depois também fica mudo.
  Ao ligar de novo, volta só o que o metal silenciou: o que já estava mudo continua
- Se você liga um microfone por outro lugar, o metal acompanha e não silencia de novo. Só mostra mudo quando todos estão
- O mudo é do Windows, e continua se o metal fechar. Enquanto for do metal, o aviso fica na barra mesmo desligado no `/config`. Ao remover o metal, o microfone volta. Programas de música que falam direto com a placa (ASIO, modo exclusivo) podem não obedecer
- **A câmera não tem botão de desligar.** O Windows não tem um: a permissão só é vista quando o programa abre a câmera, e programas de fora da loja podem passar por cima dela. Para desligar, use o programa. O painel leva até ele e às permissões do Windows
- Para ter um atalho: no `/config`, **Atalhos**, clique no `+` de **Silenciar o microfone**. Ele vem sem teclas, e quem já tinha um `keys.txt` precisa pôr nele uma linha, como `alt+b = mic`. Como os outros, só vale com o metal organizando as janelas. Sem ninguém usando o microfone, a barra mostra por 3 segundos como ele ficou

## Notificações

As que já passaram ficam em uma lista, por programa, com a mais nova primeiro. Abre com `Alt-N`, `Win-A`, o sino da barra ou `/notificacoes` no spotlight. O sino fica colorido quando chega uma que você ainda não viu ali.

- **Responder**: clique no campo, escreva e `Enter`. Vale na lista e na notificação que acabou de aparecer, que espera enquanto você escreve. `Esc` sai do campo. Se o programa não receber, o texto continua ali para tentar de novo
- **Na lista**: `↑` `↓` escolhem, `Enter` abre, `→` responde, `Delete` dispensa. O `×` do nome do programa dispensa todas as dele, e **Limpar tudo** pede confirmação
- É a mesma lista do Windows: o que sai de uma sai da outra. Ela continua valendo com as notificações do metal desligadas no `/config`
- O campo só aparece quando o programa manda a notificação pelo Windows, com um campo de resposta, e diz ao Windows quem recebe. As que um programa desenha em uma janela dele, como o Teams pode fazer, não passam pelo Windows, e o metal não as vê
- Os atalhos só valem com o metal organizando as janelas, e mudam em `/config`, **Atalhos** (`notices` no `keys.txt`). Quem já deu outro uso a um deles fica com o seu

## Mixer

O som de cada programa, em metal líquido por cima da tela, que se mexe com o que está tocando. Abre com `Alt-V` ou `/mixer` no spotlight. O volume da barra continua abrindo o mixer pequeno.

![O mixer: dois programas tocando, como icosaedros de metal, e dois em silêncio](docs/mixer.png)

- **Lâmpada de lava**: cada programa é uma bolha. O volume é o tamanho dela, e quem toca mais alto pulsa, esquenta e sobe. O grave estica, a batida dá um tranco, e ela balança como gelatina. Os agudos soltam faíscas
- **Sólidos de Platão**: na lâmpada, quem toca vira um deles, pela faixa do som que mais se destaca, do grave ao agudo: cubo (até 120 Hz), icosaedro (até 400), octaedro (até 1400), tetraedro (até 5000) e dodecaedro. A faixa é a do som todo do computador, então os que tocam juntos têm a mesma forma. Em silêncio voltam a ser redondos
- **Poça que dança**: cada programa é uma coluna que sai da poça, com a altura do volume. A superfície ondula com os graves à esquerda, as vozes no meio e os agudos à direita, e as batidas jogam gotas
- O estilo, e o quanto de cor extra (**Psicodelia**), se escolhem em `/config`, **Mixer**
- Roda do mouse ou arrastar em cima de um programa: volume. Clique: mudo. Fora deles, a roda muda o volume do computador, e um clique fecha. No teclado, `←→` escolhe, `↑↓` muda o volume, `Enter` é o mudo e `Esc` fecha
- Aparecem até 8 programas. Com mais, ficam os que tocaram por último
- O metal só escuta o som enquanto o mixer está aberto. Mede e joga fora: nada é gravado nem sai do computador
- Com **Metal em movimento** desligado, ou sem animações no Windows, ele fica parado, e nem escuta
- `Alt-V` só vale com o metal organizando as janelas, e muda em `/config`, **Atalhos** (`mixer` no `keys.txt`). Quem já deu outro uso a ele fica com o seu

## Processos

Quanto cada programa aberto usa, em gráficos de metal líquido por cima da tela. Abre com `Alt-K`, ou com um clique no anel do processador ou no da memória. `/processos` no spotlight mostra só a lista e filtra.

- **CPU à esquerda, RAM à direita**: cada fatia é um dos quatro programas que mais usam, e a cinza são os outros. O anel fino em volta é o total do computador. Embaixo, os últimos segundos. Um programa tem a mesma cor nos dois lados
- **No meio**, a lista e as bolhas dos que dá para fechar. Clicar em uma fatia, em um nome ou em uma bolha escolhe o programa na lista
- Em telas com menos de 1180 pontos de largura fica só a lista. O metal só flui enquanto está aberto, e para com **Metal em movimento** desligado no `/config`
- `Alt-K` só vale com o metal organizando as janelas, e muda em `/config`, **Atalhos** (`programs` no `keys.txt`). Ele era um segundo atalho do foco para cima, que continua em `Alt-↑`. Quem já deu outro uso a ele fica com o seu

- Uma linha por programa: os vários processos de um navegador contam juntos. Os sem janela aparecem mais apagados
- **Processador**: a parte do computador todo que ele usou no último segundo, como no Gerenciador de Tarefas. O total de cima é o do anel
- **Memória**: a que é só dele (o conjunto de trabalho particular), o mesmo número do Gerenciador de Tarefas. A soma não dá o total do anel, que inclui o que os programas dividem e o que é do próprio Windows
- **Fechar** (`×` ou `Delete`) pede às janelas dele que fechem, e ele ainda pode perguntar se é para salvar. Com várias janelas, pede de novo. Se continuar aberto, ou se não tiver janela, dá para forçar: pede de novo, e perde o que não foi salvo
- Não dá para encerrar o metal, os serviços e o que o Windows precisa para funcionar. Programas abertos como administrador o Windows não deixa, e a linha diz isso
- Enquanto o mouse está na lista, ou um programa está escolhido, ninguém muda de lugar. Os que fecham ficam apagados até você soltar

Pelo teclado: `↑↓` escolhe, `Enter` vai até a janela dele, `Delete` fecha, `←→` troca a ordem. `Esc` fecha. Só mede com a lista aberta, uma vez por segundo.

## Conversões

No spotlight, com `em`, `para`, `in` ou `to`, em português ou em inglês, com ou sem acento. A resposta é a primeira linha.

- **Medidas**: `180 lb em kg`, `72 f em c`, `100 km/h em mph`, `1h30 em min`, `1/2 pol em mm`. Comprimento, peso, volume, área, velocidade, tempo, temperatura, energia, potência, pressão e dados. Sem internet
- **Dados**: KB, MB e GB vão de 1000 em 1000. Para contar de 1024 em 1024, como o Windows faz, use KiB, MiB e GiB. A linha diz qual foi usado. Galão, xícara (`cup`) e onça líquida são os dos Estados Unidos
- **Moedas**: `50 usd em brl`, `R$ 100 em dólar`, `€20 em reais`, `5 mil reais em euros`. A linha mostra o dia da cotação. Ela é uma referência dos bancos centrais, não o preço de um banco ou cartão. Sem internet, vale a última guardada
- **Horários**: `15h em tóquio`, `9:30 ny em lisboa`, `agora em londres`. O horário de verão é o do dia de hoje, pelos dados do Windows, e a linha avisa se lá já é outro dia
- Sem dizer para o quê, `50 usd` vai para a moeda da região do Windows, `180 lb` para kg e `9:30 ny` para a hora daqui
- `1.500` é mil e quinhentos ou um e meio conforme o formato de números do Windows. Na dúvida, a linha mostra o que foi entendido

## Área de transferência

`Alt-Espaço` e `Alt-4` mostram o que foi copiado desde que o metal abriu, do mais novo para o mais antigo, com o programa de onde veio e há quanto tempo.
Com o spotlight fechado, `Alt-4` continua indo ao workspace 4.

- Digite para filtrar, sem precisar de acentos. O nome do programa também vale
- `Enter` ou um clique: cola na janela em que você estava. Se ela não deixa, como as de administrador, só copia, e o rodapé diz `copiar` em vez de `colar`
- `Ctrl-P`: fixa ou desafixa. `Delete`: apaga do histórico. `Ctrl-Shift-Delete` duas vezes, ou **limpar tudo**: apaga todos, menos os fixados
- `Esc`, ou `Alt-4` de novo: volta à busca

Tudo fica só na memória, nunca no disco, e some quando o metal fecha, também os fixados. O que os gerenciadores de senhas marcam como secreto não entra.
Cabem 100 itens e 64 MB, com até 30 fixados; os mais antigos saem primeiro. Textos acima de 4 MB e imagens grandes demais (80 MB sem compressão) ficam de fora.
De um texto volta só o texto, sem a formatação. Para desligar, e esquecer tudo: `/config`, **Geral**, **Histórico do que é copiado**.

## Stremio

Os vídeos vêm dos addons, como no Stremio. O metal começa com os que só dizem onde assistir (WatchHub) e trazem legendas (OpenSubtitles).

- `/stremio addons` lista os instalados e os que o Stremio divulga. `Enter` instala, e em um instalado remove. `/stremio addons legendas` filtra
- Para um que não está na lista, cole o link dele: `/stremio https://.../manifest.json`. Links `stremio://` também servem
- Os que dizem `configurar` abrem a página deles no navegador. No fim, copie o link que ela dá e cole aqui
- O filme continua de onde parou, no mesmo vídeo. Se um não abre, a lista volta para você escolher outro

Os addons são outros: os da sua conta do Stremio não vêm para cá. Eles ficam em `%LOCALAPPDATA%\Metal\stremio.json`, com as chaves que você tiver
posto neles. Cada addon é feito por alguém, e o que ele oferece é por conta dele.

## Janelas

O metal organiza as janelas sozinho. Para desligar: `/config`, **Janelas**, **Organizar as janelas**. `/janelas` no spotlight faz o mesmo, e `Alt-Shift-e`
só desliga. Sem isso não há workspaces nem os atalhos das janelas, e cada uma fica onde você puser; a barra, o dock e o resto continuam.
A escolha fica no `metal.json` (`"tiles": false`).

Os atalhos ficam no `keys.txt`, que começa [assim](src/keys.txt), e dá para mudar de dois jeitos, que mexem no mesmo arquivo:

- No `/config`, aba **Atalhos**: clique nas teclas e aperte as novas, ou no `+` para somar outra. Se já são de outra ação, ele pergunta
- Em um editor: ao salvar já vale. É por aqui que entram ações novas, como abrir outro programa. Os comentários ficam como estão

Se outro programa já usa um deles (o painel da NVIDIA quer o `Alt-R`),
o metal passa na frente enquanto está aberto.

- Cada workspace tem um formato, e o lugar de cada janela depende só dele, não de qual estava em uso. Uma janela nova fica com o último lugar

  | Atalho | Formato |
  | --- | --- |
  | `Win-Alt-1` | **Fibonacci**, o padrão: a primeira ocupa a metade esquerda, e cada uma das outras, metade do que sobra |
  | `Win-Alt-2` | **Principal**: a primeira ocupa a metade esquerda, e as outras se empilham na direita |
  | `Win-Alt-3` | **Colunas** iguais |
  | `Win-Alt-4` | **Linhas** iguais |
  | `Win-Alt-5` | **Grade** |

- O atalho do formato que já está em uso volta os tamanhos ao normal. Para trocar quem está em cada lugar: `Alt-Shift` e as setas, ou o mouse
- `Alt-g` leva a janela em uso para o maior espaço
- `Alt-Shift-s` agora é a [foto da tela](#o-que-tem), e levar o workspace ao monitor de baixo passou para `Alt-Shift-x`. Quem já tinha um `keys.txt` recebe isso nele, uma vez só, e apenas se não tinha mudado essa linha. Se `Alt-Shift-s` já era de outra coisa, continua sendo, e a foto fica sem teclas no `/config`
- Quem já tinha um `keys.txt` precisa copiar para ele as linhas `layout` e `promote` do [novo](src/keys.txt)
- Maximizada, em tela cheia, minimizada ou flutuando, a janela guarda o lugar dela e volta para ele
- Com o mouse: solta em cima de outra, as duas trocam de lugar. Em outro monitor, muda para ele. Pela borda, muda o tamanho
- Janelas de tamanho fixo, como o cliente do League of Legends, flutuam no tamanho delas, e nenhum atalho muda isso. As que nascem em tela cheia ficam assim
- Só as que estão lado a lado ficam transparentes sem o foco. Com outra janela atrás, as letras se misturariam

As janelas dos outros workspaces ficam escondidas. Se o metal cair, elas aparecem sozinhas. Se não, `metal.exe --restore`.
Janelas de programas abertos como administrador não se mexem: o Windows não deixa.

## Legenda

Os modelos ficam em `%LOCALAPPDATA%\Metal\captions`, e por enquanto são postos ali à mão (uns 2 GB):

- `engine\`: `sherpa-onnx-c-api.dll` e os `onnxruntime*.dll`, do [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx/releases) **1.13.8**, `win-x64-shared-MT-Release-no-tts`. Tem que ser essa versão
- `speech\`: `encoder`, `decoder` e `joiner` (`.int8.onnx`) e o `tokens.txt`, do `sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11`, dos modelos do mesmo projeto
- `translator\`: o `llama-server.exe` e os `.dll` do [llama.cpp](https://github.com/ggml-org/llama.cpp/releases), `win-vulkan-x64`
- `translator.gguf`: o [Hy-MT2-1.8B-Q4_K_M](https://huggingface.co/tencent/Hy-MT2-1.8B-GGUF)

Sem os dois últimos a legenda funciona, sem traduzir. A fala usa o processador, e a tradução a placa de vídeo, com cerca de 1,3 GB. A primeira tradução em um computador pode levar meio minuto. Com o processador muito ocupado ela atrasa. O atalho, como os outros, só vale com o metal organizando as janelas.

## Privacidade

O metal não coleta dados e não tem telemetria. O que sai do computador:

- Um `ping` para 1.1.1.1 (Cloudflare) a cada 5 segundos, quando há internet, para medir a qualidade. Para desligar: `/config`, **Barra e ilha**, **Medir a internet (ping)**
- Uma pergunta à API do GitHub ao abrir e a cada 3 horas, quando há internet: qual é a última versão. Leva só a versão do seu metal, no `User-Agent`. Se há uma nova, ela é baixada de lá. Para desligar: `/config`, **Atualização**, **Atualizar sozinho**
- Com a letra aberta na ilha, o título, o artista, o álbum e a duração da música vão para o [LRCLIB](https://lrclib.net), que guarda as letras. Só ouvir não manda nada. As letras ficam na memória, e somem quando o metal fecha. Para desligar: `/config`, **Barra e ilha**, **Letras das músicas**
- O que você busca com `/yt` vai para o YouTube, com o idioma do metal (português e Brasil, ou inglês e Estados Unidos), e com `/sp` para o Spotify. Só quando você usa
- Ao digitar uma conversão de moeda, um pedido da tabela de cotações ao [frankfurter.dev](https://frankfurter.dev), no máximo a cada 6 horas. É sempre o mesmo pedido, da tabela toda: nem o valor nem as moedas saem daqui. A última fica em `%LOCALAPPDATA%\Metal\rates.json`
- O que você busca e abre com `/stremio` vai para o Stremio e para os addons que você instalou. Em um torrent, os outros que o baixam veem o seu endereço na internet, e você envia partes do vídeo para eles enquanto assiste
- Se você marcar o Neovim no instalador, os programas dele vêm do GitHub, do nodejs.org, do npm e do hpjansson.org, e cada um é conferido. Depois, o autocomplete de TypeScript pode buscar no npm os tipos dos pacotes que o projeto usa

Os títulos das janelas, as notificações e os arquivos que a busca encontra ficam na memória e não vão para lugar nenhum. Quem usa o microfone e a câmera também: o metal
só abre o microfone quando você grava a tela com ele ou liga a legenda, nunca a câmera, e só guarda, em `%LOCALAPPDATA%\Metal\mic.json`, quais microfones ele silenciou.
As fotos da tela vão só para a área de transferência, e para um arquivo se você clicar em salvar. O histórico do Windows (`Win-V`), se estiver ligado, guarda e pode sincronizar o que se copia.

As gravações da tela ficam só no computador, na pasta Vídeos. O microfone só entra com `Alt-Shift-m`.

O mixer escuta o que o computador toca só enquanto está aberto, para se mexer com o som. Nada disso é guardado nem sai daqui.

A legenda ouve e traduz sem internet. O que é dito fica na memória pelos segundos em que está na tela, e não vai para nenhum arquivo.

## Code signing policy

A assinatura vai ser pedida ao programa gratuito para código aberto, e ainda não vale para as versões publicadas. Quando valer:

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

- Committers, reviewers e approvers: [luquintas1](https://github.com/luquintas1)
- Privacidade: a seção [acima](#privacidade)

Só é assinado o que o [GitHub Actions](.github/workflows/build.yml) compilou a partir deste repositório.

## Compilar

```powershell
cargo build --release
```

Precisa do Rust e das Build Tools do Visual Studio, com o SDK do Windows. A primeira vez leva uns 15 minutos, por causa do Rune.
O instalador sai do [Inno Setup](https://jrsoftware.org/isinfo.php) 6.5 ou mais novo, com os passos do [workflow](.github/workflows/build.yml). O ícone, do `assets/icon.py`.

Quem guarda os ajustes com os dotfiles pode pôr um `metal.json` em `~/dotfiles`, ou na pasta da variável `DOTFILES`: o metal usa essa pasta
no lugar da `%LOCALAPPDATA%\Metal`. Se houver um `appearance.ps1` nela, ele recebe `-Accent`, `-Radius`, `-Gap` e `-Dim` a cada mudança, para levar o visual a outros programas.

O Neovim do instalador é o de `neovim/config`: `neovim/build.ps1` compila as cores das linguagens, e `installer/try-neovim.ps1` testa.
Com `ISCC /DTrial`, o instalador fica ao lado do seu metal, sem fechar nada.

## Contribuir

Como um pull request vira versão, e como publicar: [CONTRIBUTING.md](CONTRIBUTING.md).

## Código

- `src/lang.rs`: os dois idiomas. Cada texto tem os dois lado a lado, onde é usado: `tr("agora", "now")`
- `src/tree.rs`: onde fica cada janela, sem saber nada do Windows. `src/tiler.rs`: leva isso para as janelas de verdade
- `src/keys.rs`: os atalhos, o `keys.txt` e a espera por uma tecla. `src/shortcuts.rs`: a aba deles no `/config`
- `src/worker.rs`: observa o computador e publica um retrato (`src/hub.rs`) que as janelas leem
- `src/sys.rs`, `src/taskbar.rs`, `src/wm.rs`: Windows, barra de tarefas e espaço reservado, e o liga e desliga das janelas
- `src/quality.rs`: mede a qualidade da internet
- `src/bar.rs`, `src/dock.rs`, `src/spot.rs`: o que aparece. `src/gauge.rs`, `src/gauge.wgsl`, `src/meter.wgsl`, `src/dial.wgsl`: os anéis, as barrinhas e o giroscópio da barra. `src/logo.rs`, `src/logo.wgsl`: a logo. `src/intro.rs`, `src/intro.wgsl`: a abertura, com as mesmas letras (`src/letters.wgsl`). `src/studio.wgsl`: o que ela e o giroscópio usam juntos. `src/look.rs`: cores e letras
- `src/place.rs`: onde ficam a barra e o dock, e o que sobra para as janelas. `src/tile.rs`: os ícones do dock, todos com o mesmo formato
- `src/island.rs`: a ilha, em uma janela por cima da barra. `src/live.rs`: o que ela conta, com o volume. `src/media.rs`: o que toca, de qualquer programa que fale com o Windows. `src/timer.rs`: o timer
- `src/lyrics.rs`: a letra da música, do LRCLIB: o que perguntar, qual resposta serve e o tempo de cada linha. `src/verses.rs`: como ela aparece na ilha
- `src/notices.rs`: a lista das notificações que já passaram, e o campo de resposta. `src/answer.rs`: os botões e o campo de cada notificação, e como a resposta chega ao programa
- `src/toasts.rs`: as notificações, e como o Windows fica quieto: o Assistente de Foco vai para "Somente alarmes" enquanto o metal está aberto. Quem já usa o Assistente de Foco continua sem ver nenhuma
- `src/shot.rs`: a foto da tela, do atalho ao arquivo. `src/still.rs`: a tela congelada, com a escolha e a lupa. São janelas simples do Windows, sem o Rune, para abrir na hora. `src/words.rs`: o texto da foto, lido pelo reconhecimento do Windows. `cargo test reads_for_real -- --ignored` o testa
- `src/record.rs`: a gravação da tela, com o encoder da placa de vídeo pelo Media Foundation. `src/grab.rs`: a tela e o mouse, sem sair da placa. `src/sound.rs`: o som. Só há um quadro novo quando algo muda na área, até 60 por segundo. Uma janela é gravada no lugar em que estava: se ela sair dali, a gravação não a segue
- `src/melt.rs`: a foto da janela que derrete ou estica por cima dela. `src/melt.wgsl`: até o dock. `src/swell.wgsl`: de um tamanho a outro
- `src/menu.rs`: o menu do botão direito no dock. `src/pins.rs`: o que foi fixado ou tirado por ele
- `src/yt.rs`: a busca do YouTube, as miniaturas e o mpv
- `src/sp.rs`: a busca do Spotify. Quem toca é outro programa, o `sp.exe`
- `src/system.rs`: a lista das configurações e ferramentas do Windows que o spotlight conhece
- `src/stremio.rs`: os filmes, os addons e o servidor do Stremio
- `src/net.rs`: a internet, o Wi-Fi e o Bluetooth. `src/radios.rs`: o que liga e desliga os dois. `src/quick.rs`: o painel rápido
- `src/privacy.rs`: quem usa o microfone e a câmera, o aviso na barra, o painel e o mudo
- `src/procs.rs`: mede os programas abertos, em uma pergunta só ao Windows, e fecha ou encerra um. `src/tasks.rs`: a lista deles, no painel e no spotlight
- `src/lava.rs`: o mixer na tela toda. `src/lava.wgsl`: a lava. `src/pool.wgsl`: a poça. `src/rave.wgsl`: o que as duas têm em comum. `src/pulse.rs`: quem escuta, e acha os graves, os agudos e as batidas. `cargo run -- --mixer saida.txt pool` abre por uns segundos e conta o que ouviu
- `src/mixer.rs`, `src/panel.rs`: o volume dos programas, e o painel do mixer, da energia e da configuração
- `src/colors.rs`: as contas com cores, e as letras que dão para ler sobre qualquer uma. `src/fonts.rs`: as fontes instaladas
- `src/themes.rs`: os temas, e a cor da barra. `src/frost.rs`: o vidro do Frosted
- `src/update.rs`: pergunta ao GitHub se há versão nova, baixa, confere e chama o instalador ao abrir
- `src/settings.rs`: os ajustes do `/config`, e como são guardados
- `src/corners.rs`, `src/frames.rs`: os cantos redondos e a borda da janela em foco
- `src/metal.rs`: o metal líquido. Só se move por uns segundos, quando algo acontece ou o mouse passa em cima
- `src/slide.rs`: as janelas que deslizam até o novo lugar. `cargo run -- --slide pasta` faz isso com três janelas de teste e guarda o que apareceu
- `src/buttons.rs`: os botões de metal por cima dos da janela em foco. `cargo run -- --buttons pasta` os mostra em uma janela de teste e guarda o que apareceu
- `src/switch.rs`: o `Alt-Tab`: o teclado, a lista, a busca e o lugar de cada janela. `cargo run -- --switch pasta` abre uma vez, sem trocar de janela, e guarda o que apareceu; com `strip` no fim, é a fita
- `src/flight.rs`, `src/drop.wgsl`: como ele aparece: as imagens ao vivo, o voo e a gota de metal
- `src/cube.rs`, `src/cube.wgsl`: o bloco que gira entre os workspaces. `cargo run -- --cube pasta` gira o monitor principal uma vez, sem trocar nada, e guarda o que apareceu
- `src/pointer.rs`: os ponteiros do mouse, e como o Windows os recebe. `cargo run -- --pointer ponteiro.png 128` desenha todos, e `cargo test melts_for_real -- --ignored` troca o seu por uns segundos
- `src/accents.rs`: os acentos de uma letra segurada. `cargo run -- --accents acentos.txt` segura algumas em uma janela própria e conta o que foi escrito
- `src/cast.rs`: o keycaster, e quem ouve o teclado para ele. `src/cast.wgsl`: a tecla. `cargo run -- --cast teclas.txt` aperta algumas e conta o que apareceu
- `src/captions.rs`, `src/captions.wgsl`: a legenda, e as letras de metal. `src/ears.rs`: quem ouve e traduz, em um processo próprio (`metal --ears`) que só existe com ela ligada. `cargo run -- --captions som.f32 saida.txt` legenda um arquivo (amostras de 32 bits, mono, 16 kHz) sem abrir o microfone, e conta o que apareceu
- `src/clip.rs`: o histórico do que é copiado. `cargo test copies_for_real -- --ignored` o testa com uma área de transferência só dele, sem tocar na sua
- `src/search.rs`, `src/open.rs`, `src/calc.rs`: o que a busca encontra, e a calculadora
- `src/convert.rs`: as conversões do spotlight. `src/rates.rs`: as moedas e as cotações. `src/zones.rs`: as cidades e a hora em cada uma

Para ver sem abrir janelas, com dados de exemplo. `$env:METAL_LANGUAGE = "en"` antes mostra em inglês (`pt`, em português), e sem ela vale o dos ajustes:

    cargo run -- --window bar-0 --size 1920x32 --snap barra.png
    cargo run -- --window bar-0 --scene notebook --size 1920x32 --snap barra-notebook.png
    cargo run -- --window spot --scene conversao --snap conversao.png
    cargo run -- --window spot --scene conversao-dados --snap conversao-dados.png
    cargo run -- --window spot --scene youtube --snap youtube.png
    cargo run -- --window spot --scene stremio --snap stremio.png
    cargo run -- --window spot --scene copiar --snap copiar.png
    cargo run -- --window panel --scene mixer --snap mixer.png
    cargo run -- --window lava --scene lava --size 1280x720 --snap lava.png
    cargo run -- --window lava --scene poca --size 1280x720 --snap poca.png
    cargo run -- --window config --scene config --size 1280x800 --snap config.png
    cargo run -- --window config --scene config-busca --size 1280x800 --snap config-busca.png
    cargo run -- --panel
    cargo run -- --window config --scene janelas --size 1280x800 --snap config-janelas.png
    cargo run -- --window config --scene dock --size 1280x800 --snap config-dock.png
    cargo run -- --window config --scene atualizar --size 1280x800 --snap config-atualizar.png
    cargo run -- --window bar-0 --scene atualizar --size 1920x32 --snap barra-atualizar.png
    cargo run -- --window config --scene fonte --size 1280x800 --snap config-fonte.png
    cargo run -- --window config --scene atalhos --size 1280x800 --snap config-atalhos.png
    cargo run -- --window panel --scene rapido --snap rapido.png
    cargo run -- --window panel --scene rapido-sem --snap rapido-wifi.png
    cargo run -- --window panel --scene rapido-notebook --snap rapido-notebook.png
    cargo run -- --window charts --scene processos --snap processos.png
    cargo run -- --charts
    cargo run -- --intro
    cargo run -- --window intro --at 1.7 --snap abertura.png
    cargo run -- --window cube-0 --scene cubo-meio --size 1920x1080 --snap cubo.png
    cargo run -- --window charts --scene processos-memoria --snap processos-memoria.png
    cargo run -- --window spot --scene processos --snap processos-busca.png
    cargo run -- --window bar-0 --scene privacidade --size 1920x32 --snap barra-privacidade.png
    cargo run -- --window bar-0 --scene privacidade-mudo --size 1920x32 --snap barra-mudo.png
    cargo run -- --window panel --scene privacidade --snap privacidade.png
    cargo run -- --window menu --scene janelas --snap menu.png
    cargo run -- --window island-0 --scene aberta --snap ilha.png
    cargo run -- --window island-0 --scene letra --snap letra.png
    cargo run -- --window island-0 --scene letra-sem-tempo --snap letra-parada.png
    cargo run -- --window island-0 --scene letra-nenhuma --snap sem-letra.png
    cargo run -- --window toasts --scene cheia --snap notificacoes.png
    cargo run -- --window panel --scene notificacoes --snap central.png
    cargo run -- --window toasts --scene foto --snap foto-aviso.png
    cargo run -- --shot foto.png arrastar
    cargo run -- --shot foto-clara.png janela Claro
    cargo run -- --shot foto-texto.png texto
    cargo run -- --shot foto-dois-monitores.png dois

Para medir a foto da tela neste computador, sem mostrar, guardar ou copiar nada:

    cargo test how_long -- --ignored --nocapture

Para gravar uma janela de teste por alguns segundos, reler os arquivos e medir o processador:

    cargo test records_for_real -- --ignored --nocapture

Para testar as janelas com algumas só dele, sem fechar o metal em uso. Espera 45 segundos sem ninguém no computador, e para se alguém voltar:

    cargo run -- --tiles resultado.txt

Para ver se tudo sai da frente de um jogo, com uma janela que imita um:

    cargo run -- --game resultado.txt

Para ver só o dock por uns segundos, com os seus programas, sem fechar o metal em uso (lado, tamanho, ampliação):

    cargo run -- --dock bottom 48 60

## Licença

[MIT](LICENSE). As licenças do que vai dentro do programa estão no `THIRD-PARTY.txt`, na pasta em que ele é instalado.
