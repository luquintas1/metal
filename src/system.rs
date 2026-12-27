//! What Windows brings with it: the pages of its settings, the control panel and the tools, by the
//! names people know them by. The list is ours because Windows tells them only in its own language,
//! and the pages of the settings to nobody.
use crate::search::{Action, Item, fold};
use crate::sys;
use std::path::{Path, PathBuf};

/// Name, other names for it, and what opens it: an address, or a program of Windows and what goes to it
const ALL: &[(&str, &str, &str)] = &[
    // Tools
    ("Gerenciador de Tarefas", "task manager, taskmgr, processos, processes", "taskmgr.exe"),
    ("Painel de Controle", "control panel", "control.exe"),
    ("Gerenciador de Dispositivos", "device manager, devmgmt, drivers, hardware", "devmgmt.msc"),
    ("Gerenciamento de Disco", "disk management, diskmgmt, partições, formatar, partitions", "diskmgmt.msc"),
    ("Gerenciamento do Computador", "computer management, compmgmt", "compmgmt.msc"),
    ("Serviços", "services", "services.msc"),
    ("Visualizador de Eventos", "event viewer, eventvwr, logs, erros", "eventvwr.msc"),
    ("Agendador de Tarefas", "task scheduler, taskschd, tarefas agendadas", "taskschd.msc"),
    ("Monitor de Recursos", "resource monitor, resmon", "resmon.exe"),
    ("Monitor de Desempenho", "performance monitor, perfmon", "perfmon.exe"),
    ("Monitor de Confiabilidade", "reliability monitor, histórico de falhas", "perfmon.exe /rel"),
    ("Editor do Registro", "registry editor, regedit, registro do windows", "regedit.exe"),
    ("Configuração do Sistema", "system configuration, msconfig, modo de segurança, boot", "msconfig.exe"),
    ("Informações do Sistema", "system information, msinfo32", "msinfo32.exe"),
    ("Diagnóstico do DirectX", "dxdiag, directx, placa de vídeo, gpu", "dxdiag.exe"),
    ("Editor de Política de Grupo", "group policy, gpedit, gpo", "gpedit.msc"),
    ("Política de Segurança Local", "local security policy, secpol", "secpol.msc"),
    ("Usuários e Grupos Locais", "local users and groups, lusrmgr", "lusrmgr.msc"),
    ("Certificados", "certificates, certmgr", "certmgr.msc"),
    ("Firewall Avançado", "windows defender firewall with advanced security, regras do firewall, portas", "WF.msc"),
    ("Limpeza de Disco", "disk cleanup, cleanmgr", "cleanmgr.exe"),
    ("Desfragmentar e Otimizar Unidades", "defragment and optimize drives, dfrgui, otimizar disco, trim", "dfrgui.exe"),
    ("Restauração do Sistema", "system restore, rstrui, ponto de restauração", "rstrui.exe"),
    ("Criar Ponto de Restauração", "create a restore point, proteção do sistema, system protection", "SystemPropertiesProtection.exe"),
    ("Unidade de Recuperação", "recovery drive, pendrive de recuperação", "RecoveryDrive.exe"),
    ("Diagnóstico de Memória", "windows memory diagnostic, mdsched, memória ram", "mdsched.exe"),
    ("Configurações Avançadas do Sistema", "advanced system settings, propriedades do sistema, system properties", "SystemPropertiesAdvanced.exe"),
    ("Variáveis de Ambiente", "environment variables, path, env", "rundll32.exe sysdm.cpl,EditEnvironmentVariables"),
    ("Efeitos Visuais e Desempenho", "performance options, visual effects, memória virtual, virtual memory, pagefile", "SystemPropertiesPerformance.exe"),
    ("Nome do Computador", "computer name, domínio, grupo de trabalho, workgroup", "SystemPropertiesComputerName.exe"),
    ("Recursos do Windows", "turn windows features on or off, optionalfeatures, ativar ou desativar recursos do windows", "OptionalFeatures.exe"),
    ("Controle de Conta de Usuário", "user account control, uac", "UserAccountControlSettings.exe"),
    ("Contas de Usuário Avançadas", "netplwiz, entrar sem senha, login automático", "netplwiz.exe"),
    ("Gerenciador de Credenciais", "credential manager, senhas salvas, passwords", "control.exe /name Microsoft.CredentialManager"),
    ("Mapa de Caracteres", "character map, charmap, símbolos", "charmap.exe"),
    ("Teclado Virtual", "on-screen keyboard, osk", "osk.exe"),
    ("Lupa", "magnifier", "magnify.exe"),
    ("Narrador", "narrator, leitor de tela", "narrator.exe"),
    ("Conexão de Área de Trabalho Remota", "remote desktop connection, mstsc, rdp", "mstsc.exe"),
    ("Prompt de Comando", "command prompt, cmd", "cmd.exe"),
    ("Bloco de Notas", "notepad", "notepad.exe"),
    ("Calibrar Cores da Tela", "display color calibration, dccw", "dccw.exe"),
    ("Ajustar Texto ClearType", "cleartype, cttune", "cttune.exe"),
    ("Versão do Windows", "winver, about windows", "winver.exe"),
    ("Lixeira", "recycle bin, trash", "shell:RecycleBinFolder"),
    ("Pasta de Inicialização", "startup folder, shell startup", "shell:Startup"),
    // Control panel
    ("Conexões de Rede", "network connections, ncpa, adaptador de rede, placa de rede, dns, ip", "control.exe ncpa.cpl"),
    ("Central de Rede e Compartilhamento", "network and sharing center", "control.exe /name Microsoft.NetworkAndSharingCenter"),
    ("Dispositivos de Som", "sound control panel, mmsys, reprodução, gravação, playback, recording", "control.exe mmsys.cpl"),
    ("Opções de Energia", "power options, powercfg, plano de energia, power plan, alto desempenho", "control.exe powercfg.cpl"),
    ("Programas e Recursos", "programs and features, appwiz, desinstalar um programa", "control.exe appwiz.cpl"),
    ("Opções da Internet", "internet options, inetcpl", "control.exe inetcpl.cpl"),
    ("Firewall do Windows", "windows defender firewall", "control.exe firewall.cpl"),
    ("Propriedades do Mouse", "mouse properties, ponteiro, aceleração do mouse, precisão do ponteiro", "control.exe main.cpl"),
    ("Propriedades do Teclado", "keyboard properties, repetição de teclas", "control.exe /name Microsoft.Keyboard"),
    ("Controles de Jogo", "game controllers, joystick, gamepad, volante", "control.exe joy.cpl"),
    ("Proteção de Tela", "screen saver, screensaver", "control.exe desk.cpl,screensaver,@screensaver"),
    ("Opções do Explorador de Arquivos", "file explorer options, folder options, opções de pasta, arquivos ocultos, extensões", "control.exe folders"),
    ("Opções de Indexação", "indexing options", "control.exe /name Microsoft.IndexingOptions"),
    ("Histórico de Arquivos", "file history", "control.exe /name Microsoft.FileHistory"),
    ("BitLocker", "criptografia de unidade, drive encryption", "control.exe /name Microsoft.BitLockerDriveEncryption"),
    // Settings
    ("Configurações", "settings, configurações do windows, ajustes", "ms-settings:"),
    ("Tela", "display, resolução, resolution, monitor, escala, brilho, brightness", "ms-settings:display"),
    ("Tela Avançada", "advanced display, taxa de atualização, refresh rate, hz", "ms-settings:display-advanced"),
    ("Elementos Gráficos", "graphics settings, desempenho gráfico, gpu", "ms-settings:display-advancedgraphics"),
    ("Luz Noturna", "night light, filtro de luz azul", "ms-settings:nightlight"),
    ("Som", "sound, áudio, audio, volume, alto-falante, saída de som, microfone", "ms-settings:sound"),
    ("Volume dos Aplicativos", "app volume, mixer de volume", "ms-settings:apps-volume"),
    ("Notificações", "notifications", "ms-settings:notifications"),
    ("Assistente de Foco", "focus assist, não perturbe, do not disturb", "ms-settings:quiethours"),
    ("Energia e Suspensão", "power and sleep, suspender, desligar a tela", "ms-settings:powersleep"),
    ("Bateria", "battery, economia de bateria", "ms-settings:batterysaver"),
    ("Armazenamento", "storage, espaço em disco, sensor de armazenamento, arquivos temporários", "ms-settings:storagesense"),
    ("Multitarefa", "multitasking, snap, encaixar janelas", "ms-settings:multitasking"),
    ("Projetar neste Computador", "projecting to this pc, miracast", "ms-settings:project"),
    ("Área de Trabalho Remota", "remote desktop settings, acesso remoto", "ms-settings:remotedesktop"),
    ("Área de Transferência", "clipboard, histórico de cópias", "ms-settings:clipboard"),
    ("Sobre o Computador", "about your pc, especificações, specs, renomear o computador", "ms-settings:about"),
    ("Bluetooth e Dispositivos", "bluetooth, devices, parear", "ms-settings:bluetooth"),
    ("Impressoras e Scanners", "printers and scanners, impressora", "ms-settings:printers"),
    ("Mouse", "botão do mouse, rolagem", "ms-settings:mousetouchpad"),
    ("Touchpad", "gestos", "ms-settings:devices-touchpad"),
    ("Digitação", "typing, correção automática, autocorrect", "ms-settings:typing"),
    ("Caneta e Windows Ink", "pen", "ms-settings:pen"),
    ("Reprodução Automática", "autoplay", "ms-settings:autoplay"),
    ("USB", "", "ms-settings:usb"),
    ("Vincular Celular", "your phone, telefone, android, iphone", "ms-settings:mobile-devices"),
    ("Rede e Internet", "network and internet, status da rede", "ms-settings:network-status"),
    ("Wi-Fi", "wifi, wireless, redes conhecidas", "ms-settings:network-wifi"),
    ("Ethernet", "rede cabeada, cabo de rede", "ms-settings:network-ethernet"),
    ("VPN", "", "ms-settings:network-vpn"),
    ("Proxy", "", "ms-settings:network-proxy"),
    ("Modo Avião", "airplane mode", "ms-settings:network-airplanemode"),
    ("Hotspot Móvel", "mobile hotspot, compartilhar internet, roteador", "ms-settings:network-mobilehotspot"),
    ("Uso de Dados", "data usage", "ms-settings:datausage"),
    ("Personalização", "personalization", "ms-settings:personalization"),
    ("Papel de Parede", "background, wallpaper, plano de fundo, tela de fundo", "ms-settings:personalization-background"),
    ("Cores", "colors, modo escuro, dark mode, tema escuro, transparência", "ms-settings:colors"),
    ("Temas", "themes, ícones da área de trabalho", "ms-settings:themes"),
    ("Tela de Bloqueio", "lock screen", "ms-settings:lockscreen"),
    ("Menu Iniciar", "start menu", "ms-settings:personalization-start"),
    ("Barra de Tarefas", "taskbar", "ms-settings:taskbar"),
    ("Fontes", "fonts", "ms-settings:fonts"),
    ("Aplicativos Instalados", "apps and features, desinstalar, uninstall, remover programas", "ms-settings:appsfeatures"),
    ("Aplicativos Padrão", "default apps, navegador padrão, default browser", "ms-settings:defaultapps"),
    ("Aplicativos de Inicialização", "startup apps, iniciar com o windows", "ms-settings:startupapps"),
    ("Recursos Opcionais", "optional features", "ms-settings:optionalfeatures"),
    ("Reprodução de Vídeo", "video playback, hdr", "ms-settings:videoplayback"),
    ("Suas Informações", "your info, conta microsoft, foto da conta", "ms-settings:yourinfo"),
    ("E-mail e Contas", "email and accounts", "ms-settings:emailandaccounts"),
    ("Opções de Entrada", "sign-in options, senha, password, pin, windows hello, impressão digital", "ms-settings:signinoptions"),
    ("Outros Usuários", "other users, família, family, criar usuário", "ms-settings:otherusers"),
    ("Acessar Trabalho ou Escola", "access work or school", "ms-settings:workplace"),
    ("Sincronizar Configurações", "sync your settings", "ms-settings:sync"),
    ("Data e Hora", "date and time, relógio, fuso horário, time zone", "ms-settings:dateandtime"),
    ("Idioma", "language, layout do teclado, keyboard layout", "ms-settings:regionlanguage"),
    ("Região", "region, formato de data", "ms-settings:regionformatting"),
    ("Fala", "speech, voz", "ms-settings:speech"),
    ("Modo de Jogo", "game mode", "ms-settings:gaming-gamemode"),
    ("Barra de Jogos", "game bar settings, xbox", "ms-settings:gaming-gamebar"),
    ("Capturas de Jogos", "game captures, game dvr, gravar tela", "ms-settings:gaming-gamedvr"),
    ("Acessibilidade", "accessibility, ease of access, tamanho do texto", "ms-settings:easeofaccess-display"),
    ("Cursor e Ponteiro", "mouse pointer, tamanho do cursor", "ms-settings:easeofaccess-mousepointer"),
    ("Filtros de Cor", "color filters, daltonismo", "ms-settings:easeofaccess-colorfilter"),
    ("Alto Contraste", "high contrast, contrast themes", "ms-settings:easeofaccess-highcontrast"),
    ("Teclas de Aderência", "sticky keys, filter keys, teclas de filtragem", "ms-settings:easeofaccess-keyboard"),
    ("Pesquisa do Windows", "searching windows, indexação", "ms-settings:cortana-windowssearch"),
    ("Privacidade", "privacy, telemetria", "ms-settings:privacy"),
    ("Privacidade da Câmera", "camera privacy, webcam", "ms-settings:privacy-webcam"),
    ("Privacidade do Microfone", "microphone privacy", "ms-settings:privacy-microphone"),
    ("Localização", "location, gps", "ms-settings:privacy-location"),
    ("Aplicativos em Segundo Plano", "background apps", "ms-settings:privacy-backgroundapps"),
    ("Windows Update", "atualizações, atualizar o windows, updates", "ms-settings:windowsupdate"),
    ("Histórico de Atualizações", "update history", "ms-settings:windowsupdate-history"),
    ("Segurança do Windows", "windows security, windows defender, antivírus, antivirus, vírus", "windowsdefender:"),
    ("Solução de Problemas", "troubleshoot", "ms-settings:troubleshoot"),
    ("Recuperação", "recovery, restaurar o pc, resetar, formatar, reset this pc", "ms-settings:recovery"),
    ("Backup", "cópia de segurança", "ms-settings:backup"),
    ("Ativação do Windows", "activation, chave do produto, product key, licença", "ms-settings:activation"),
    ("Localizar meu Dispositivo", "find my device", "ms-settings:findmydevice"),
    ("Para Desenvolvedores", "for developers, modo de desenvolvedor, developer mode", "ms-settings:developers"),
    ("Programa Windows Insider", "windows insider", "ms-settings:windowsinsider"),
];

pub struct Setting {
    pub item: Item,
    /// Its other names, folded
    pub also: Vec<String>,
}

impl Setting {
    /// Whether an installed program is this same tool. A page of the settings never is
    pub fn is(&self, app: &Item) -> bool {
        let Action::Setting(target) = &self.item.action else { return false };
        let page = target.strip_prefix("ms-settings:").is_some_and(|p| !p.is_empty());
        !page && (self.item.folded == app.folded || self.also.contains(&app.folded))
    }
}

/// The ones this Windows has: Home comes without the policies
pub fn load() -> Vec<Setting> {
    ALL.iter()
        .filter(|(_, _, target)| address(target) || program(target).is_some())
        .map(|&(name, also, target)| Setting {
            item: Item { name: name.into(), folded: fold(name), action: Action::Setting(target), folder: false, exe: String::new() },
            also: also.split(", ").filter(|a| !a.is_empty()).map(fold).collect(),
        })
        .collect()
}

fn address(target: &str) -> bool {
    target.contains(':')
}

fn parts(target: &str) -> (&str, &str) {
    target.split_once(' ').unwrap_or((target, ""))
}

/// Where the program of a target is
fn program(target: &str) -> Option<PathBuf> {
    let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()));
    let name = parts(target).0;
    [windows.join("System32").join(name), windows.join(name)].into_iter().find(|p| p.exists())
}

pub fn open(target: &str) {
    if address(target) {
        sys::open(target, "");
    } else if let Some(p) = program(target) {
        sys::open(p.to_string_lossy(), parts(target).1);
    }
}

/// Where it belongs, to show beside its name
pub fn place(target: &str) -> &'static str {
    if target.starts_with("ms-settings:") {
        "Configurações do Windows"
    } else if target.starts_with("control.exe ") {
        "Painel de Controle"
    } else {
        "Ferramenta do Windows"
    }
}

/// As `search::load_icon` wants it
pub fn icon(target: &str) -> String {
    let file = |p: &Path| format!("file:{}", p.display());
    match target {
        "windowsdefender:" => "app:Microsoft.Windows.SecHealthUI_cw5n1h2txyewy!SecHealthUI".into(),
        t if t.starts_with("shell:") => format!("file:{t}"),
        t if address(t) => "app:windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(),
        // It has no icon of its own
        t if t.starts_with("rundll32.exe") => icon("SystemPropertiesAdvanced.exe"),
        t => program(t).map_or_else(String::new, |p| file(&p)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn each_one_is_there_once() {
        let names: HashSet<_> = ALL.iter().map(|s| fold(s.0)).collect();
        let targets: HashSet<_> = ALL.iter().map(|s| s.2).collect();
        assert_eq!((names.len(), targets.len()), (ALL.len(), ALL.len()));
        assert!(load().iter().any(|s| s.item.name == "Gerenciador de Tarefas"));
    }

    /// Of every one that this Windows has. Needs a desktop
    #[test]
    #[ignore]
    fn all_have_icons() {
        sys::init_com();
        let bare: Vec<_> = load().into_iter().filter(|s| {
            let Action::Setting(target) = &s.item.action else { return true };
            crate::search::load_icon(&icon(target), 64).is_none()
        }).map(|s| s.item.name).collect();
        assert_eq!(bare, Vec::<String>::new());
    }
}
