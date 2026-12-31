# Showcase do Metal: 5 minutos

**A ideia que tem que ficar:** o Windows inteiro com outra cara e outro ritmo, em um programa só.

Os atalhos são os do `keys.txt` deste computador. O que tem ✱ ainda não está na 0.2.0 publicada.

## Antes de começar

- [ ] `Alt-Espaço`, `/sair`. Fechar o Metal também apaga o histórico do que foi copiado, que aparece na demo
- [ ] Copiar depois só coisas que podem aparecer: um texto, um link, uma cor
- [ ] Fechar Teams, Outlook e WhatsApp: as notificações aparecem na tela
- [ ] Workspace 1 vazio. Workspace 2 com o Paint. Workspace 3 com o Bloco de Notas, sem nada escrito
- [ ] Uma música com letra pronta para tocar, já testada na ilha
- [ ] Internet funcionando, para a cotação e a letra
- [ ] Tudo no monitor principal
- [ ] Um ensaio inteiro, com cronômetro

## Roteiro

### 0:00 · A virada (25 s)

**Faça:** comece com o Metal fechado, no Windows de sempre. Espere dois segundos. Abra o Metal.

**Fale:** "Esse é o Windows que todo mundo conhece. E esse é o mesmo Windows, com o Metal. Barra, dock, busca, notificações e janelas: um programa só, feito em Rust."

### 0:25 · As janelas se arrumam sozinhas (60 s)

**Faça:**
1. No workspace 1, `Alt-Enter` quatro vezes, sem pressa. Cada terminal acha o seu lugar
2. `Win-Alt-2`, `Win-Alt-3`, `Win-Alt-5`, e `Win-Alt-1` para voltar
3. `Alt-←` e `Alt-→` para mudar o foco. `Alt-Shift-→` para trocar de lugar
4. Arraste uma janela com o mouse para cima de outra: as duas trocam
5. `Alt-2`, `Alt-1`: ir e voltar entre workspaces

**Fale:** "Eu não arrumei nada disso. Abro, e ela acha o lugar. Se quero outro formato, é uma tecla. E quem prefere o mouse usa o mouse."

### 1:25 · Uma busca para tudo (65 s)

**Faça:** `Alt-Espaço`, e um de cada vez, apagando entre eles:

| Digite | Mostra |
| --- | --- |
| `modo escuro` | A configuração do Windows, pelo que se quer mudar |
| `50 usd em brl` | A cotação, e `Enter` copia |
| `15h em tóquio` | O fuso |
| `/timer 5` | `Enter`: a contagem aparece na ilha |

**Fale:** "Não preciso lembrar onde o Windows escondeu cada coisa. Escrevo o que eu quero. Converte moeda, horário, medida. E com barra, vira comando."

### 2:30 · Da tela para onde eu quiser (40 s)

**Faça:**
1. `Alt-2`, com o Paint em foco
2. `Alt-Shift-S`: mostre a lupa e arraste uma área
3. `Alt-Espaço`, `Alt-4`: o histórico, com a foto no topo
4. `Enter`: cola no Paint

**Fale:** "A tela congela, eu escolho, e já está copiado. E tudo que copiei continua aqui. Só na memória: fechou o Metal, sumiu."

### 3:10 · A ilha (35 s)

**Faça:** dê play. Deixe a ilha crescer sozinha. Passe o mouse em cima, abra a letra no balão e fique em silêncio por alguns versos.

**Fale:** "A ilha conta o que está acontecendo: a música, o volume, o timer que eu deixei rodando. E a letra acompanha."

Pause a música antes de seguir.

### 3:45 · Quem está pesando ✱ (30 s)

**Faça:** `Alt-3`, `Alt-K`. Deixe os gráficos fluírem por uns segundos. Clique em uma fatia. Escolha o Bloco de Notas na lista, `Delete`. `Esc`.

**Fale:** "CPU de um lado, memória do outro, e cada programa com a mesma cor nos dois. Achei o que não quero, fecho daqui."

Este é o momento mais bonito. Não fale por cima dos primeiros segundos.

### 4:15 · Com a sua cara (25 s)

**Faça:** `Alt-Espaço`, `/config`, **Cores**. Passe por Tokyo Night, Frosted e Algodão-doce. Mude a cor de destaque. Volte para OpenCode e Laranja.

**Fale:** "São doze temas e qualquer cor. Muda na hora: a barra, o dock, a borda das janelas, até o ponteiro do mouse ✱."

### 4:40 · Fechamento (20 s)

**Faça:** feche o painel e deixe a tela limpa, com a barra e o dock aparecendo.

**Fale:** "O Metal é gratuito e de código aberto. Não pede administrador e não tem telemetria. Se não gostar, `/sair`, e o Windows volta como era. Está em github.com/luquintas1/metal."

## Se der errado

| Aconteceu | Faça |
| --- | --- |
| Sem internet | Troque a cotação por `10 pol em cm`, que funciona offline |
| A letra não veio | Mostre só o player, e siga para o `Alt-K` |
| Uma janela não se encaixa | É de administrador ou de tamanho fixo. Feche e siga |
| O Metal travou | `metal.exe --restore` devolve a barra e as janelas (o comando inteiro está no [README](../README.md)) |
| Está atrasado | Corte a ilha, depois a foto da tela. Não corte as janelas nem o `Alt-K` |

## Perguntas que vão aparecer

- **Funciona no Windows 11?** Foi feito para o 10 (2004 ou mais novo) e o 11. As notas da 0.2.0 dizem que ainda falta testar o 11 em uso real
- **O Windows avisa que é perigoso?** O instalador ainda não é assinado. O SHA-256 está na página da versão, para conferir
- **E em jogos?** Em tela cheia tudo sai da frente, e os atalhos ficam com o jogo
- **O que sai do meu computador?** O ping, a checagem de versão, e o que você pede: letra, cotação e buscas. Está tudo no README, e o ping e a checagem desligam no `/config`

## Se for vídeo

- O próprio Metal grava ✱: `Alt-Shift-G`, `Enter` com o mouse no monitor principal. As mesmas teclas param, e o MP4 fica em Vídeos
- Ele não grava a virada do começo, porque precisa estar aberto. Grave essa parte com outro programa, ou comece direto nas janelas
- Ele leva o som do computador. Em vídeo público, música protegida pode dar bloqueio: use uma livre
- Para gravar a voz junto, dê teclas a `record mic` no `/config`, **Atalhos**. Aqui ele está sem, porque `Alt-Shift-M` abre o Teams
- Boa última frase: "E este vídeo foi gravado com o próprio Metal"

**Versão de 45 segundos, para redes:** quatro janelas abrindo (10 s), os formatos (8 s), `50 usd em brl` (6 s), `Alt-K` (10 s), três temas (7 s), o logo e o link (4 s). Sem voz, com a tecla escrita na tela.
