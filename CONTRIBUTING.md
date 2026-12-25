# Como uma mudança chega em quem usa

Cada mudança é um pull request. **O que está na `main` entra na próxima versão; o que está em um PR aberto, espera.**

1. **Abra o PR.** O [workflow](.github/workflows/build.yml) roda os testes, monta o instalador e testa instalar, abrir, atualizar e remover.
   Para experimentar antes de decidir, baixe o `metal-setup` em *Artifacts*, no fim da página do workflow.
2. **Dê um título para quem usa.** Ele vira uma linha das notas. A etiqueta diz onde: `enhancement` em *Novidades*, `bug` em *Correções*, e sem elas em *Por dentro*.
3. **Decida.** Fazer o merge é pôr na próxima versão. Para tirar algo que já entrou, use o botão *Revert* no PR. Para planejar mais longe, use os *milestones* do GitHub.

## Ver o que vem na próxima

```powershell
./installer/version.ps1
```

Mostra o que já entrou desde a última versão, e o que está aberto. Não muda nada.

## Publicar

```powershell
./installer/version.ps1 patch   # 0.1.1 -> 0.1.2: só correções
./installer/version.ps1 minor   # 0.1.1 -> 0.2.0: novidades
```

Ele cria o branch `versao/X.Y.Z` a partir da `main` do GitHub, com o número novo e as notas em `docs/notas/X.Y.Z.md`, e abre o PR da versão.
Seus arquivos não são tocados: ele trabalha em uma pasta temporária. Com `-Local`, para antes de enviar.

Revise as notas nesse PR. **O merge dele publica**: o workflow monta tudo de novo, testa, cria a tag e a release. A partir daí ela **se instala
sozinha** em quem usa, na próxima vez que o metal abrir, então o PR da versão é a última conferência. Se algo falhar antes de publicar, nada sai: corrija com outro PR, ou rode o workflow de novo.

Uma versão publicada não se troca. Se saiu com problema, desmarque-a como *latest* no GitHub, para o metal parar de instalá-la em quem ainda não recebeu, e publique outra: quem já recebeu só sai dela com uma versão maior.
