<p align="center"><img src="assets/logo.svg" alt="WinRust" width="120"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>O shell do Windows, reconstruído em Rust.</b><br>
A barra de tarefas, o Iniciar, o gerenciador de arquivos, as Configurações, o Gerenciador de Tarefas e a pesquisa como pequenos programas nativos desenhados pela GPU.<br>
<sub>Edição RE · Design Obsidian</sub></p>

<p align="center">
  <img alt="Windows 10 e 11, x64" src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0f172a?logo=windows&logoColor=white">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024%20edition-0f172a?logo=rust&logoColor=white">
  <img alt="Desenhado com Direct2D e DirectComposition" src="https://img.shields.io/badge/drawn%20with-Direct2D%20%C2%B7%20DirectComposition-0f172a">
  <img alt="Licença MIT ou Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-0f172a">
</p>

<p align="center">
  <a href="https://github.com/limeflash/winrust-re/releases/latest"><b>Baixar</b></a> ·
  <a href="#instalação">Instalação</a> ·
  <a href="#um-passeio">Passeio</a> ·
  <a href="#como-é-feito">Como é feito</a> ·
  <a href="#números">Números</a> ·
  <a href="#para-desenvolvedores">Desenvolvedores</a>
</p>

<p align="center"><a href="README.md">English</a> | <a href="README.ru.md">Русский</a> | <a href="README.ja.md">日本語</a> | Português (Brasil) | <a href="README.zh.md">简体中文</a></p>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/hero-light.webp">
  <img alt="O gerenciador de arquivos e o Gerenciador de Tarefas sobre a barra flutuante, no design Obsidian" src="docs/screenshots/hero.webp">
</picture>

<p align="center"><sub>Todas as imagens desta página foram desenhadas pelos próprios programas, sem interface, a partir dos dados de demonstração deles (<code>--render</code>, <a href="scripts/readme-shots.py">scripts/readme-shots.py</a>). Elas seguem o tema do seu GitHub.</sub></p>

> [!WARNING]
> O WinRust desativa a Pesquisa do Windows, oculta a barra de tarefas e pode substituir o Explorer como shell. O exe não tem assinatura de código, então o SmartScreen vai exibir um aviso. Um ponto de restauração é criado antes da instalação e cada alteração é desfeita na desinstalação, mas teste antes em uma máquina reserva ou em uma VM.

## O que você ganha

| | Programa | O que é | O que substitui |
|---|---|---|---|
| ▣ | **topbar** | A barra em todos os monitores, com Iniciar e pesquisa, configurações rápidas, central de notificações, calendário, Visão de Tarefas e áreas de trabalho virtuais, listas de atalhos, visualizações de janelas, Alt+Tab e Win+X, uma ferramenta de captura de tela e de gravação de tela | A barra de tarefas e seus menus flutuantes |
| ▤ | **rust-explorer** | Um gerenciador de arquivos com abas, painel de visualização e seus próprios mecanismos de cópia e ZIP; ele também desenha a área de trabalho | O Explorador de Arquivos, opcionalmente como shell |
| ⚙ | **rust-settings** | Tela, som, energia, rede, Bluetooth, aplicativos, aplicativos padrão, notificações, privacidade, teclado e mouse, data e hora, personalização, Windows Update | As Configurações do Windows para essas páginas |
| ◔ | **rtaskmgr** | Processos, desempenho, histórico de aplicativos, inicialização, usuários, detalhes, serviços, além de Velocidade (perfis de jogo e de trabalho) e O que está lento | O Gerenciador de Tarefas (Ctrl+Shift+Esc) |
| ⌕ | **rust-search** | Pesquisa em todas as unidades NTFS em milissegundos, Alt+Espaço | A Pesquisa do Windows |
| ▦ | **WinRust Disk** | Um mapa de uso do disco lido diretamente da MFT | — |
| ◐ | **Visualizador de fotos** | Um visualizador rápido, com rotação por EXIF, oferecido em "Abrir com" | — |
| ⬇ | **O instalador** | Um único exe: Expresso ou Personalizado, cinco idiomas, atualizações assinadas, um botão para desfazer tudo | — |

Também incluídos: **rs-shell** (mantém a sessão ativa quando o Explorer não é o shell), **reshell** (atalhos de teclado da área de trabalho e um watchdog que devolve a barra de tarefas se a barra travar), **rs-du** (limpador de disco com quarentena de 30 dias) e, apenas na linha de comando, **debloat** (telemetria, Copilot, Recall e anúncios; reversível) e **purge** (remove os aplicativos da Store incluídos; irreversível, lista antes). Um terminal está em desenvolvimento: o núcleo VT e a camada ConPTY já estão prontos e testados.

## Um passeio

<table>
<tr>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/explorer-light.webp"><img alt="Gerenciador de arquivos" src="docs/screenshots/explorer.webp"></picture>
<p><b>Gerenciador de arquivos.</b> Abas, painel de visualização, unidades com o espaço livre, unidades de rede mapeadas. "Mostrar na pasta" a partir de qualquer programa seleciona e centraliza o arquivo, uma atualização mantém sua rolagem e sua seleção, e um <code>.zip</code> abre como uma pasta.</p>
</td>
<td width="50%" valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/taskmgr-light.webp"><img alt="Gerenciador de Tarefas" src="docs/screenshots/taskmgr.webp"></picture>
<p><b>Gerenciador de Tarefas.</b> Processos agrupados por aplicativo, com CPU, memória, disco, rede e GPU, modo de eficiência, encerrar a árvore da tarefa; Desempenho, Histórico de aplicativos, Aplicativos de inicialização com o atraso de boot que cada um causou, Usuários, Detalhes, Serviços.</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/settings-light.webp"><img alt="Configurações, Tela" src="docs/screenshots/settings.webp"></picture>
<p><b>Configurações.</b> Resolução, taxa de atualização, escala, HDR e o arranjo de vários monitores arrastando; cada mudança de modo precisa de confirmação e volta sozinha após 15 segundos.</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/settings-network-light.webp"><img alt="Configurações, Rede" src="docs/screenshots/settings-network.webp"></picture>
<p><b>Rede.</b> Wi-Fi em todos os adaptadores (senha ou 802.1X), Ethernet com seus endereços, VPN e proxy, modo avião, tudo por meio de APIs Win32 documentadas, nada executado como comando.</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/taskmgr-speed-light.webp"><img alt="Gerenciador de Tarefas, Velocidade" src="docs/screenshots/taskmgr-speed.webp"></picture>
<p><b>Velocidade.</b> Perfis de Jogo e de Trabalho que param serviços em segundo plano e os iniciam de novo (com o Jogo ativo, programas em segundo plano que mantêm um núcleo ocupado entram em modo de eficiência), limpeza da memória em espera, menos trabalho em segundo plano, NTFS mais rápido, um arquivo hosts que bloqueia anúncios, VBS desligado para jogos (pergunta antes). Cada opção é opcional e é desfeita na desinstalação.</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/disk-light.webp"><img alt="WinRust Disk" src="docs/screenshots/disk.webp"></picture>
<p><b>WinRust Disk.</b> Um treemap do drive inteiro em segundos, lido da MFT; a exclusão tem uma verificação que recusa pastas do sistema.</p>
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/photos-light.webp"><img alt="Visualizador de fotos" src="docs/screenshots/photos.webp"></picture>
<p><b>Visualizador de fotos.</b> Abre em cerca de 47 ms, com a imagem sendo decodificada enquanto a janela ainda está sendo criada; tira de filme, detalhes e "Definir como papel de parede".</p>
</td>
<td valign="top">
<picture><source media="(prefers-color-scheme: light)" srcset="docs/screenshots/installer-light.webp"><img alt="Instalador" src="docs/screenshots/installer.webp"></picture>
<p><b>Instalador.</b> Escolha os componentes com uma prévia ao vivo de cada um; o Expresso instala o conjunto seguro e mantém o Explorer no lugar.</p>
</td>
</tr>
</table>

## Personalize

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/bar-shapes-light.webp">
  <img alt="As três formas da barra: Clássica, Flutuante e Dock" src="docs/screenshots/bar-shapes.webp">
</picture>

- **Três formas:** Clássica (de borda a borda), Flutuante (recuada, arredondada, com sombra), Dock (uma pílula centralizada, tão larga quanto os botões).
- **Claro, Escuro ou Automático** (segue o Windows), cinco cores de destaque (azul, verde-azulado, lilás, âmbar, rosa) ou qualquer cor que você escolher, a opacidade da barra e modelos que salvam um visual completo.
- **A barra onde você quiser:** borda inferior, esquerda ou direita; três tamanhos; ocultação automática; botões à esquerda, como no Windows 10, ou só o Iniciar no canto esquerdo; botões fixados são reordenados arrastando; uma barra em cada monitor, mostrando as janelas daquele monitor ou todas; Ctrl+Alt+W organiza as janelas abertas em mosaico e Ctrl+Alt+T abre o Terminal.
- **Animações** completas, reduzidas ou desligadas. **Idiomas:** English, Русский, 日本語, Português (Brasil), 简体中文, trocados na hora.

Tudo fica atrás da engrenagem no canto esquerdo da barra.

## Como é feito

As decisões que definem o WinRust, e o motivo de cada uma.

1. **Uma camada de desenho para todos os programas.** `ui/` (`winrust-ui`) é nossa: Direct2D e DirectWrite para desenhar, DirectComposition para a barra e seus painéis, moldura de janela própria (cantos de 16 px, sombra, teste de acerto dos layouts Snap), widgets (campo de texto, lista, rolagem, sobreposição) cuja lógica fica em modelos testados sem janela. Sem .NET, sem WebView, sem Electron; cada app inicia em dezenas de milissegundos.
2. **Uma imagem que você pode testar.** Toda janela pode se desenhar em um PNG sem janela (`--render`), passar por todos os estados nos dois temas e em duas escalas (`--render-all`), verificar a si mesma contra o caminho ao vivo (`--selftest`) e medir seus quadros (`--bench`). O instalador e o gerenciador de arquivos executam o fluxo completo de mensagens em testes unitários contra um backend falso. As imagens acima vêm desse caminho.
3. **Um shell sem o Explorer.** Com o rust-explorer como shell, o `rs-shell` mantém a sessão: a área de trabalho, os programas de inicialização automática, a passagem de bastão no login. Algumas páginas do Windows são aplicativos da Store que só abrem enquanto o Explorer é o shell; para elas, o Explorer é *emprestado* enquanto a página estiver aberta, com o token normal do usuário, e a barra entrega antes o papel de "taskman" do shell. Sem essa passagem, o Windows mantém a janela da página ocultada (cloaked): invisível, mas em execução.
4. **Direitos normais para o que você inicia.** A barra pode rodar elevada; o que ela inicia recebe o token da própria sessão (um processo pai com direitos normais), então seus aplicativos nunca herdam privilégios de administrador.
5. **Eventos, não polling.** A barra segue os hooks WinEvent em vez de listar janelas em um temporizador; as pastas são monitoradas; os quadros são cadenciados pelo compositor na taxa de atualização do monitor, e nada é desenhado quando nada muda. Quando o Explorer aparece brevemente no login, a barra oculta suas barras de tarefas em todos os monitores sem disputar a tela com elas.
6. **Rápido onde importa.** O rust-search lê a Master File Table do NTFS diretamente e se mantém atualizado pelo diário de mudanças USN. O gerenciador de arquivos tem seu próprio copiador (paralelo em SSDs, sem buffer para arquivos grandes, origens removidas só depois que tudo chegou), seu próprio motor de ZIP (deflate em todos os núcleos) e extração de 7z.
7. **Tudo pode ser desfeito.** Cada valor original é salvo antes de ser alterado e restaurado na desinstalação; uma restauração que falha mantém seus backups para nova tentativa, em vez de descartá-los; se a barra travar, o reshell devolve a barra de tarefas. As atualizações são um manifesto assinado com ed25519, mais um SHA-256 para cada arquivo, e nunca são mais antigas que a versão instalada.
8. **Todos os monitores, todos os DPIs.** Uma barra por monitor, consciência de DPI por monitor (v2), ícones da área de trabalho e arrastar e soltar em todos os monitores.

```mermaid
flowchart LR
  installer["plugin-launcher.exe<br/>instalador · atualizador · diário de desfazer"]
  subgraph shell["O shell"]
    bar["topbar<br/>barra · Iniciar · painéis"]
    rsshell["rs-shell<br/>mantém a sessão"]
    reshell["reshell<br/>atalhos · watchdog"]
    explorer["rust-explorer<br/>gerenciador de arquivos · área de trabalho"]
  end
  subgraph apps["Aplicativos"]
    settings["rust-settings"]
    taskmgr["rtaskmgr"]
    search["rust-search<br/>rs · rs-launcher"]
    disk["WinRust Disk"]
    photos["Visualizador de fotos"]
  end
  ui[("winrust-ui<br/>Direct2D · DirectComposition · componentes")]
  common[("winrust-common<br/>idiomas · estilos · registro · processos · MFT")]
  installer -- "instala, salva os originais" --> shell
  installer --> apps
  reshell -- "devolve a barra de tarefas" --> bar
  rsshell -- "mantém a área de trabalho, empresta o Explorer" --> explorer
  shell --> ui
  apps --> ui
  shell --> common
  apps --> common
```

## Números

Uma máquina (Windows 11, notebook Ryzen, SSD NTFS); ordens de grandeza, não resultados de laboratório.

| Medição | Windows | WinRust | |
|---|---|---|---|
| Encontrar um arquivo em qualquer lugar de C: (rust-search vs `dir /s` em uma pasta) | 8.340 ms | 45 ms | **185× mais rápido** |
| Copiar 5.000 arquivos pequenos, ~160 MB (copiador próprio vs IFileOperation, o motor do Explorer) | 16,3 s | 2,3 s | **7× mais rápido** |
| Compactar os mesmos arquivos em um ZIP (vs `Compress-Archive`) | 48,4 s | 0,75 s | **64× mais rápido** |
| Copiar um arquivo de 1 GB | 0,58 s | 0,60 s | o mesmo |
| Executável do gerenciador de arquivos | 3.280 KB (explorer.exe) | 1.870 KB | 43% menor |
| Executável do Gerenciador de Tarefas | 5.791 KB (Taskmgr.exe) | 1.718 KB | 70% menor |
| Gerenciador de arquivos, memória privada em execução | | 6 MB | |

Os números de pesquisa, cópia e ZIP foram medidos com os mesmos motores antes do redesenho Obsidian (`cargo test -p rust-explorer --release bench -- --ignored` para o copiador e o ZIP); a pesquisa lê um índice MFT pronto, que custa cerca de 50 MB de memória, enquanto o `dir` percorre o disco. Os tamanhos dos executáveis são da build atual. A memória e a CPU ociosa da nova barra desenhada na GPU estão sendo medidas de novo e serão publicadas aqui.

## Instalação

1. Baixe o `WinRust.exe` da [versão mais recente](https://github.com/limeflash/winrust-re/releases/latest) (Windows 10/11, x64), ou [compile-o](#compilar).
2. Execute como administrador.
3. Escolha **Expresso (recomendado)**: pesquisa, Gerenciador de Tarefas, a barra, Configurações, Disco e o visualizador de fotos, mantendo o Explorer no lugar. Ou **Personalizado**, para escolher, inclusive usar o rust-explorer como shell. Os componentes são instalados na ordem certa; um que falhar não interrompe os outros, e a última página lista cada um com seu resultado.

Se o UAC pedir a senha de outro administrador, as configurações por usuário continuam indo para o usuário conectado; se o instalador não conseguir identificar quem é, ele para antes de alterar qualquer coisa. Pesquisa do Windows ausente (uma imagem LTSC reduzida) é um aviso, não um erro.

**Atualizações.** Uma tarefa agendada `WinRust-update` verifica a versão mais recente deste repositório na inicialização e uma vez por dia, valida o manifesto assinado e o hash de cada arquivo, e recusa qualquer coisa mais antiga que a versão instalada. Um programa em execução muda para a nova versão na próxima vez que iniciar. Log: `%ProgramData%\plugin-launcher\install.log`. Para desativar, desabilite a tarefa; **Remover tudo** a exclui. Para atualizar manualmente, execute um `WinRust.exe` mais novo e pressione **Atualizar**.

## Remover

- **Remover tudo** no instalador desfaz tudo: a Pesquisa do Windows, a barra de tarefas, o Explorer e os serviços voltam.
- Sem o instalador: **Configurações → Aplicativos → Aplicativos instalados → WinRust → Desinstalar** faz o mesmo.
- Um componente: `plugin-launcher uninstall <name>`.
- **Ficou sem barra de tarefas ou área de trabalho?** Ctrl+Alt+Del → Gerenciador de Tarefas → Executar nova tarefa → `explorer.exe`; depois execute o instalador e pressione **Remover tudo**.

## O que muda no Windows

| Componente | Alterações |
|---|---|
| rust-search | Desativa o serviço Pesquisa do Windows, bloqueia o SearchHost.exe e oculta a caixa de pesquisa da barra de tarefas |
| rtaskmgr | `taskmgr.exe` é redirecionado para ele (o arquivo do sistema não é alterado); instala o rs-du; as opções da página Velocidade são opcionais e são desfeitas na desinstalação |
| topbar | Oculta a barra de tarefas padrão; instala o reshell, o rs-du e um bloco opcional de perfil do PowerShell (`zoxide`, `rg`, `eza`, `bat`; ocioso se faltar algum) |
| rust-explorer | Pastas abrem nele; o Explorer deixa de ser o shell (e volta se a barra falhar); em instalações novas, ajusta InventorySvc, lfsvc, DoSvc e o limite de divisão do svchost quando os valores podem ser salvos. Requer topbar |
| rust-settings, Disk, Visualizador de fotos | Apenas os arquivos deles, um atalho no Iniciar e, no visualizador, uma entrada em "Abrir com" |
| debloat (linha de comando) | Serviços e políticas; valores antigos são salvos e restaurados na desinstalação |
| purge (linha de comando) | **Irreversível.** Remove os aplicativos incluídos para todos os usuários e da imagem; execute `purge.exe` primeiro, ele apenas lista |

Os valores originais ficam em `HKLM\SOFTWARE\plugin-launcher\<component>`; arquivos do sistema são contornados, nunca excluídos.

## Para desenvolvedores

```
src/          the installer (plugin-launcher.exe): PLUGINS table, install/ (one file per component), update/, cli.rs, ui/
common/       winrust-common: languages (t!/tf!), styles and palettes, registry, processes, Settings lending, MFT reader
ui/           winrust-ui: window host, Direct2D/DirectComposition renderer, widgets, --render/--selftest/--bench
plugins/      one crate per program: topbar, rust-explorer, rs-shell, rust-settings, rtaskmgr-win32, winrust-disk, photoview,
              rust-search (own workspace), rust-term, rs-du, debloat, purge, chrome-rs (not installable yet)
ReShell/      reshell: desktop hotkeys and the bar's watchdog
scripts/      build, update one plugin, release, the README pictures
```

### Compilar

Windows x64, Rust 1.100+ com a toolchain MSVC.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1   # plugins -> payload\ -> target\release\plugin-launcher.exe
cargo test --workspace --release                                   # and: cd plugins\rust-search; cargo test --release
```

| Script | O que faz |
|---|---|
| `build-all.ps1` | Tudo: plugins, `payload\`, o instalador com eles dentro |
| `build-plugins.ps1` | Somente os plugins, em `payload\` |
| `update-plugin.ps1 <plugin>` | Recompila e reinstala um plugin instalado (pede administrador) |
| `user-mode.ps1`, `dev-update.ps1` | Executa as partes do shell a partir de `%LOCALAPPDATA%`, sobre o Explorer, sem administrador |
| `readme-shots.py` | Desenha as imagens desta página a partir dos executáveis compilados |
| `bench.ps1` | O benchmark de pesquisa e do Gerenciador de Tarefas |

### Ver uma janela sem executá-la

```powershell
target\release\rust-explorer.exe --render out.png state=images light scale=1.5
target\release\topbar.exe --render-panel out.png calendar width=1440 height=900
target\release\rtaskmgr-win32.exe --render-all shots\        # every state, dark and light, 1x and 1.5x
```

### Linha de comando (administrador)

```
plugin-launcher list
plugin-launcher install <plugin>... --yes     (or `all`; without --yes it only prints the warnings)
plugin-launcher update <plugin>|all           (reinstall from payload\ next to the exe: the developer path)
plugin-launcher uninstall <plugin>
plugin-launcher rollback --yes                (remove everything)
plugin-launcher autoupdate                    (one update check now)
```

Códigos de saída: 0 sucesso, 1 um componente falhou, 2 argumentos inválidos. Para adicionar um idioma: as macros `t!`/`tf!` em `common/` e o enum `Lang`. Para adicionar um plugin: um crate em `plugins/`, uma linha em `payload.txt`, `src/install/<name>.rs` com um par instalar/desinstalar que salva os originais primeiro, e uma entrada em `PLUGINS`.

## Créditos

O WinRust:RE é um fork do [**WinRust** de Lemxy](https://github.com/Lemxy/WinRust); o design original, o instalador, o rust-search, o copiador e a maior parte do trabalho de sistema vêm dele e dos [colaboradores](CONTRIBUTORS.md) dele. Esta edição acrescenta o redesenho Obsidian sobre o `winrust-ui` e o trabalho descrito acima. Bugs e ideias para esta edição: [issues](https://github.com/limeflash/winrust-re/issues).

## Licença

Você pode escolher entre [MIT](LICENSE-MIT) ou [Apache-2.0](LICENSE-APACHE), conforme preferir.
