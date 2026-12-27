//! What Windows brings with it: the pages of its settings, the control panel and the tools, by the
//! names people know them by. The list is ours because Windows tells them only in its own language,
//! and the pages of the settings to nobody.
use crate::lang::{self, Tr, tr};
use crate::search::{Action, Item, fold};
use crate::sys;
use std::path::{Path, PathBuf};

/// Name in each language, other names for it in any of them, and what opens it: an address, or a program of Windows and what goes to it
const ALL: &[(Tr, &str, &str)] = &[
    // Tools
    (Tr("Gerenciador de Tarefas", "Task Manager"), "taskmgr, processos, processes", "taskmgr.exe"),
    (Tr("Painel de Controle", "Control Panel"), "", "control.exe"),
    (Tr("Gerenciador de Dispositivos", "Device Manager"), "devmgmt, drivers, hardware", "devmgmt.msc"),
    (Tr("Gerenciamento de Disco", "Disk Management"), "diskmgmt, partições, formatar, partitions", "diskmgmt.msc"),
    (Tr("Gerenciamento do Computador", "Computer Management"), "compmgmt", "compmgmt.msc"),
    (Tr("Serviços", "Services"), "", "services.msc"),
    (Tr("Visualizador de Eventos", "Event Viewer"), "eventvwr, logs, erros", "eventvwr.msc"),
    (Tr("Agendador de Tarefas", "Task Scheduler"), "taskschd, tarefas agendadas", "taskschd.msc"),
    (Tr("Monitor de Recursos", "Resource Monitor"), "resmon", "resmon.exe"),
    (Tr("Monitor de Desempenho", "Performance Monitor"), "perfmon", "perfmon.exe"),
    (Tr("Monitor de Confiabilidade", "Reliability Monitor"), "histórico de falhas", "perfmon.exe /rel"),
    (Tr("Editor do Registro", "Registry Editor"), "regedit, registro do windows", "regedit.exe"),
    (Tr("Configuração do Sistema", "System Configuration"), "msconfig, modo de segurança, boot", "msconfig.exe"),
    (Tr("Informações do Sistema", "System Information"), "msinfo32", "msinfo32.exe"),
    (Tr("Diagnóstico do DirectX", "DirectX Diagnostic Tool"), "dxdiag, directx, placa de vídeo, gpu", "dxdiag.exe"),
    (Tr("Editor de Política de Grupo", "Group Policy Editor"), "group policy, gpedit, gpo", "gpedit.msc"),
    (Tr("Política de Segurança Local", "Local Security Policy"), "secpol", "secpol.msc"),
    (Tr("Usuários e Grupos Locais", "Local Users and Groups"), "lusrmgr", "lusrmgr.msc"),
    (Tr("Certificados", "Certificates"), "certmgr", "certmgr.msc"),
    (Tr("Firewall Avançado", "Windows Firewall with Advanced Security"), "windows defender firewall with advanced security, regras do firewall, portas", "WF.msc"),
    (Tr("Limpeza de Disco", "Disk Cleanup"), "cleanmgr", "cleanmgr.exe"),
    (Tr("Desfragmentar e Otimizar Unidades", "Defragment and Optimize Drives"), "dfrgui, otimizar disco, trim", "dfrgui.exe"),
    (Tr("Restauração do Sistema", "System Restore"), "rstrui, ponto de restauração", "rstrui.exe"),
    (Tr("Criar Ponto de Restauração", "Create a Restore Point"), "proteção do sistema, system protection", "SystemPropertiesProtection.exe"),
    (Tr("Unidade de Recuperação", "Recovery Drive"), "pendrive de recuperação", "RecoveryDrive.exe"),
    (Tr("Diagnóstico de Memória", "Windows Memory Diagnostic"), "mdsched, memória ram", "mdsched.exe"),
    (Tr("Configurações Avançadas do Sistema", "Advanced System Settings"), "propriedades do sistema, system properties", "SystemPropertiesAdvanced.exe"),
    (Tr("Variáveis de Ambiente", "Environment Variables"), "path, env", "rundll32.exe sysdm.cpl,EditEnvironmentVariables"),
    (Tr("Efeitos Visuais e Desempenho", "Visual Effects and Performance"), "performance options, visual effects, memória virtual, virtual memory, pagefile", "SystemPropertiesPerformance.exe"),
    (Tr("Nome do Computador", "Computer Name"), "domínio, grupo de trabalho, workgroup", "SystemPropertiesComputerName.exe"),
    (Tr("Recursos do Windows", "Windows Features"), "turn windows features on or off, optionalfeatures, ativar ou desativar recursos do windows", "OptionalFeatures.exe"),
    (Tr("Controle de Conta de Usuário", "User Account Control"), "uac", "UserAccountControlSettings.exe"),
    (Tr("Contas de Usuário Avançadas", "Advanced User Accounts"), "netplwiz, entrar sem senha, login automático", "netplwiz.exe"),
    (Tr("Gerenciador de Credenciais", "Credential Manager"), "senhas salvas, passwords", "control.exe /name Microsoft.CredentialManager"),
    (Tr("Mapa de Caracteres", "Character Map"), "charmap, símbolos", "charmap.exe"),
    (Tr("Teclado Virtual", "On-Screen Keyboard"), "osk", "osk.exe"),
    (Tr("Lupa", "Magnifier"), "", "magnify.exe"),
    (Tr("Narrador", "Narrator"), "leitor de tela", "narrator.exe"),
    (Tr("Conexão de Área de Trabalho Remota", "Remote Desktop Connection"), "mstsc, rdp", "mstsc.exe"),
    (Tr("Prompt de Comando", "Command Prompt"), "cmd", "cmd.exe"),
    (Tr("Bloco de Notas", "Notepad"), "", "notepad.exe"),
    (Tr("Calibrar Cores da Tela", "Display Color Calibration"), "dccw", "dccw.exe"),
    (Tr("Ajustar Texto ClearType", "Adjust ClearType Text"), "cleartype, cttune", "cttune.exe"),
    (Tr("Versão do Windows", "About Windows"), "winver", "winver.exe"),
    (Tr("Lixeira", "Recycle Bin"), "trash", "shell:RecycleBinFolder"),
    (Tr("Pasta de Inicialização", "Startup Folder"), "shell startup", "shell:Startup"),
    // Control panel
    (Tr("Conexões de Rede", "Network Connections"), "ncpa, adaptador de rede, placa de rede, dns, ip", "control.exe ncpa.cpl"),
    (Tr("Central de Rede e Compartilhamento", "Network and Sharing Center"), "", "control.exe /name Microsoft.NetworkAndSharingCenter"),
    (Tr("Dispositivos de Som", "Sound Devices"), "sound control panel, mmsys, reprodução, gravação, playback, recording", "control.exe mmsys.cpl"),
    (Tr("Opções de Energia", "Power Options"), "powercfg, plano de energia, power plan, alto desempenho", "control.exe powercfg.cpl"),
    (Tr("Programas e Recursos", "Programs and Features"), "appwiz, desinstalar um programa", "control.exe appwiz.cpl"),
    (Tr("Opções da Internet", "Internet Options"), "inetcpl", "control.exe inetcpl.cpl"),
    (Tr("Firewall do Windows", "Windows Firewall"), "windows defender firewall", "control.exe firewall.cpl"),
    (Tr("Propriedades do Mouse", "Mouse Properties"), "ponteiro, aceleração do mouse, precisão do ponteiro", "control.exe main.cpl"),
    (Tr("Propriedades do Teclado", "Keyboard Properties"), "repetição de teclas", "control.exe /name Microsoft.Keyboard"),
    (Tr("Controles de Jogo", "Game Controllers"), "joystick, gamepad, volante", "control.exe joy.cpl"),
    (Tr("Proteção de Tela", "Screen Saver"), "screensaver", "control.exe desk.cpl,screensaver,@screensaver"),
    (Tr("Opções do Explorador de Arquivos", "File Explorer Options"), "folder options, opções de pasta, arquivos ocultos, extensões", "control.exe folders"),
    (Tr("Opções de Indexação", "Indexing Options"), "", "control.exe /name Microsoft.IndexingOptions"),
    (Tr("Histórico de Arquivos", "File History"), "", "control.exe /name Microsoft.FileHistory"),
    (Tr::same("BitLocker"), "criptografia de unidade, drive encryption", "control.exe /name Microsoft.BitLockerDriveEncryption"),
    // Settings
    (Tr("Configurações", "Settings"), "configurações do windows, ajustes", "ms-settings:"),
    (Tr("Tela", "Display"), "resolução, resolution, monitor, escala, brilho, brightness", "ms-settings:display"),
    (Tr("Tela Avançada", "Advanced Display"), "taxa de atualização, refresh rate, hz", "ms-settings:display-advanced"),
    (Tr("Elementos Gráficos", "Graphics Settings"), "desempenho gráfico, gpu", "ms-settings:display-advancedgraphics"),
    (Tr("Luz Noturna", "Night Light"), "filtro de luz azul", "ms-settings:nightlight"),
    (Tr("Som", "Sound"), "áudio, audio, volume, alto-falante, saída de som, microfone", "ms-settings:sound"),
    (Tr("Volume dos Aplicativos", "App Volume"), "mixer de volume", "ms-settings:apps-volume"),
    (Tr("Notificações", "Notifications"), "", "ms-settings:notifications"),
    (Tr("Assistente de Foco", "Focus Assist"), "não perturbe, do not disturb", "ms-settings:quiethours"),
    (Tr("Energia e Suspensão", "Power and Sleep"), "suspender, desligar a tela", "ms-settings:powersleep"),
    (Tr("Bateria", "Battery"), "economia de bateria", "ms-settings:batterysaver"),
    (Tr("Armazenamento", "Storage"), "espaço em disco, sensor de armazenamento, arquivos temporários", "ms-settings:storagesense"),
    (Tr("Multitarefa", "Multitasking"), "snap, encaixar janelas", "ms-settings:multitasking"),
    (Tr("Projetar neste Computador", "Projecting to this PC"), "miracast", "ms-settings:project"),
    (Tr("Área de Trabalho Remota", "Remote Desktop"), "remote desktop settings, acesso remoto", "ms-settings:remotedesktop"),
    (Tr("Área de Transferência", "Clipboard"), "histórico de cópias", "ms-settings:clipboard"),
    (Tr("Sobre o Computador", "About your PC"), "especificações, specs, renomear o computador", "ms-settings:about"),
    (Tr("Bluetooth e Dispositivos", "Bluetooth and Devices"), "bluetooth, devices, parear", "ms-settings:bluetooth"),
    (Tr("Impressoras e Scanners", "Printers and Scanners"), "impressora", "ms-settings:printers"),
    (Tr::same("Mouse"), "botão do mouse, rolagem", "ms-settings:mousetouchpad"),
    (Tr::same("Touchpad"), "gestos", "ms-settings:devices-touchpad"),
    (Tr("Digitação", "Typing"), "correção automática, autocorrect", "ms-settings:typing"),
    (Tr("Caneta e Windows Ink", "Pen and Windows Ink"), "pen", "ms-settings:pen"),
    (Tr("Reprodução Automática", "AutoPlay"), "", "ms-settings:autoplay"),
    (Tr::same("USB"), "", "ms-settings:usb"),
    (Tr("Vincular Celular", "Your Phone"), "telefone, android, iphone", "ms-settings:mobile-devices"),
    (Tr("Rede e Internet", "Network and Internet"), "status da rede", "ms-settings:network-status"),
    (Tr::same("Wi-Fi"), "wifi, wireless, redes conhecidas", "ms-settings:network-wifi"),
    (Tr::same("Ethernet"), "rede cabeada, cabo de rede", "ms-settings:network-ethernet"),
    (Tr::same("VPN"), "", "ms-settings:network-vpn"),
    (Tr::same("Proxy"), "", "ms-settings:network-proxy"),
    (Tr("Modo Avião", "Airplane Mode"), "", "ms-settings:network-airplanemode"),
    (Tr("Hotspot Móvel", "Mobile Hotspot"), "compartilhar internet, roteador", "ms-settings:network-mobilehotspot"),
    (Tr("Uso de Dados", "Data Usage"), "", "ms-settings:datausage"),
    (Tr("Personalização", "Personalization"), "", "ms-settings:personalization"),
    (Tr("Papel de Parede", "Background"), "wallpaper, plano de fundo, tela de fundo", "ms-settings:personalization-background"),
    (Tr("Cores", "Colors"), "modo escuro, dark mode, tema escuro, transparência", "ms-settings:colors"),
    (Tr("Temas", "Themes"), "ícones da área de trabalho", "ms-settings:themes"),
    (Tr("Tela de Bloqueio", "Lock Screen"), "", "ms-settings:lockscreen"),
    (Tr("Menu Iniciar", "Start Menu"), "", "ms-settings:personalization-start"),
    (Tr("Barra de Tarefas", "Taskbar"), "", "ms-settings:taskbar"),
    (Tr("Fontes", "Fonts"), "", "ms-settings:fonts"),
    (Tr("Aplicativos Instalados", "Apps and Features"), "desinstalar, uninstall, remover programas", "ms-settings:appsfeatures"),
    (Tr("Aplicativos Padrão", "Default Apps"), "navegador padrão, default browser", "ms-settings:defaultapps"),
    (Tr("Aplicativos de Inicialização", "Startup Apps"), "iniciar com o windows", "ms-settings:startupapps"),
    (Tr("Recursos Opcionais", "Optional Features"), "", "ms-settings:optionalfeatures"),
    (Tr("Reprodução de Vídeo", "Video Playback"), "hdr", "ms-settings:videoplayback"),
    (Tr("Suas Informações", "Your Info"), "conta microsoft, foto da conta", "ms-settings:yourinfo"),
    (Tr("E-mail e Contas", "Email and Accounts"), "", "ms-settings:emailandaccounts"),
    (Tr("Opções de Entrada", "Sign-in Options"), "senha, password, pin, windows hello, impressão digital", "ms-settings:signinoptions"),
    (Tr("Outros Usuários", "Other Users"), "família, family, criar usuário", "ms-settings:otherusers"),
    (Tr("Acessar Trabalho ou Escola", "Access Work or School"), "", "ms-settings:workplace"),
    (Tr("Sincronizar Configurações", "Sync your Settings"), "", "ms-settings:sync"),
    (Tr("Data e Hora", "Date and Time"), "relógio, fuso horário, time zone", "ms-settings:dateandtime"),
    (Tr("Idioma", "Language"), "layout do teclado, keyboard layout", "ms-settings:regionlanguage"),
    (Tr("Região", "Region"), "formato de data", "ms-settings:regionformatting"),
    (Tr("Fala", "Speech"), "voz", "ms-settings:speech"),
    (Tr("Modo de Jogo", "Game Mode"), "", "ms-settings:gaming-gamemode"),
    (Tr("Barra de Jogos", "Game Bar"), "game bar settings, xbox", "ms-settings:gaming-gamebar"),
    (Tr("Capturas de Jogos", "Game Captures"), "game dvr, gravar tela", "ms-settings:gaming-gamedvr"),
    (Tr("Acessibilidade", "Ease of Access"), "accessibility, tamanho do texto", "ms-settings:easeofaccess-display"),
    (Tr("Cursor e Ponteiro", "Mouse Pointer"), "tamanho do cursor", "ms-settings:easeofaccess-mousepointer"),
    (Tr("Filtros de Cor", "Color Filters"), "daltonismo", "ms-settings:easeofaccess-colorfilter"),
    (Tr("Alto Contraste", "High Contrast"), "contrast themes", "ms-settings:easeofaccess-highcontrast"),
    (Tr("Teclas de Aderência", "Sticky Keys"), "filter keys, teclas de filtragem", "ms-settings:easeofaccess-keyboard"),
    (Tr("Pesquisa do Windows", "Windows Search"), "searching windows, indexação", "ms-settings:cortana-windowssearch"),
    (Tr("Privacidade", "Privacy"), "telemetria", "ms-settings:privacy"),
    (Tr("Privacidade da Câmera", "Camera Privacy"), "webcam", "ms-settings:privacy-webcam"),
    (Tr("Privacidade do Microfone", "Microphone Privacy"), "", "ms-settings:privacy-microphone"),
    (Tr("Localização", "Location"), "gps", "ms-settings:privacy-location"),
    (Tr("Aplicativos em Segundo Plano", "Background Apps"), "", "ms-settings:privacy-backgroundapps"),
    (Tr::same("Windows Update"), "atualizações, atualizar o windows, updates", "ms-settings:windowsupdate"),
    (Tr("Histórico de Atualizações", "Update History"), "", "ms-settings:windowsupdate-history"),
    (Tr("Segurança do Windows", "Windows Security"), "windows defender, antivírus, antivirus, vírus", "windowsdefender:"),
    (Tr("Solução de Problemas", "Troubleshoot"), "", "ms-settings:troubleshoot"),
    (Tr("Recuperação", "Recovery"), "restaurar o pc, resetar, formatar, reset this pc", "ms-settings:recovery"),
    (Tr::same("Backup"), "cópia de segurança", "ms-settings:backup"),
    (Tr("Ativação do Windows", "Windows Activation"), "activation, chave do produto, product key, licença", "ms-settings:activation"),
    (Tr("Localizar meu Dispositivo", "Find my Device"), "", "ms-settings:findmydevice"),
    (Tr("Para Desenvolvedores", "For Developers"), "modo de desenvolvedor, developer mode", "ms-settings:developers"),
    (Tr("Programa Windows Insider", "Windows Insider Program"), "windows insider", "ms-settings:windowsinsider"),
];

pub struct Setting {
    /// In Portuguese and in English
    items: [Item; 2],
    /// Its other names, folded
    pub also: Vec<String>,
}

impl Setting {
    pub fn item(&self) -> &Item {
        &self.items[lang::english() as usize]
    }

    /// In the language that is not in use, where it is only one more name
    pub fn other(&self) -> &Item {
        &self.items[!lang::english() as usize]
    }

    /// Whether an installed program is this same tool. A page of the settings never is
    pub fn is(&self, app: &Item) -> bool {
        let Action::Setting(target) = &self.items[0].action else { return false };
        let page = target.strip_prefix("ms-settings:").is_some_and(|p| !p.is_empty());
        !page && (self.items.iter().any(|i| i.folded == app.folded) || self.also.contains(&app.folded))
    }
}

/// The ones this Windows has: Home comes without the policies
pub fn load() -> Vec<Setting> {
    ALL.iter()
        .filter(|(_, _, target)| address(target) || program(target).is_some())
        .map(|&(name, also, target)| Setting {
            items: [name.0, name.1].map(|name| Item { name: name.into(), folded: fold(name), action: Action::Setting(target), folder: false, exe: String::new() }),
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
        tr("Configurações do Windows", "Windows Settings")
    } else if target.starts_with("control.exe ") {
        tr("Painel de Controle", "Control Panel")
    } else {
        tr("Ferramenta do Windows", "Windows tool")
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
        let names = |of: fn(Tr) -> &'static str| ALL.iter().map(|s| fold(of(s.0))).collect::<HashSet<_>>().len();
        let targets: HashSet<_> = ALL.iter().map(|s| s.2).collect();
        assert_eq!((names(|t| t.0), names(|t| t.1), targets.len()), (ALL.len(), ALL.len(), ALL.len()));
        assert!(load().iter().any(|s| s.item().name == "Gerenciador de Tarefas"));
    }

    /// Of every one that this Windows has. Needs a desktop
    #[test]
    #[ignore]
    fn all_have_icons() {
        sys::init_com();
        let bare: Vec<_> = load().into_iter().filter(|s| {
            let Action::Setting(target) = &s.item().action else { return true };
            crate::search::load_icon(&icon(target), 64).is_none()
        }).map(|s| s.item().name.clone()).collect();
        assert_eq!(bare, Vec::<String>::new());
    }
}
