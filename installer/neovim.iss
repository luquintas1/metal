; The complete Neovim, that is offered and starts unchecked. Everything comes from who makes it, and is
; checked before it is used. It all stays in {app}\neovim, and the config in %LOCALAPPDATA%\metal-nvim
#define Get(str Name, str Url, str Sha, int Size) \
  'Source: "' + Url + '"; DestName: "' + Name + '-' + Copy(Sha, 1, 8) + (Pos(".tar.gz", Url) > 0 ? '.tar.gz' : '.zip') + '"; DestDir: "{app}\neovim\' + Name + \
  '"; Hash: "' + Sha + '"; ExternalSize: ' + Str(Size) + '; Tasks: neovim; Check: Needs(''' + Name + ''', ''' + Sha + \
  '''); Flags: external download extractarchive recursesubdirs createallsubdirs ignoreversion'
#define GH "https://github.com"

[CustomMessages]
ptbr.Neovim=Instalar também o Neovim completo, para programar (baixa uns 250 MB e ocupa uns 900 MB)
en.Neovim=Also install a complete Neovim, for programming, with its menus in Portuguese (downloads some 250 MB and takes some 900 MB)
ptbr.NeovimIcon=Neovim do Metal
en.NeovimIcon=Metal's Neovim
ptbr.NeovimOpen=O Neovim do metal está aberto. Feche a janela dele e clique em Voltar para tentar de novo.
en.NeovimOpen=Metal's Neovim is open. Close its window and click Back to try again.
ptbr.NeovimPreparing=Preparando o Neovim: servidores de linguagem e plugins. Leva alguns minutos...
en.NeovimPreparing=Preparing Neovim: language servers and plugins. It takes a few minutes...
ptbr.NeovimFailed=O metal foi instalado, mas o Neovim ficou incompleto. Confira a internet e rode este instalador de novo: ele continua de onde parou.%n%nOs detalhes estão em %1
en.NeovimFailed=Metal was installed, but Neovim is incomplete. Check the internet and run this installer again: it goes on from where it stopped.%n%nThe details are in %1

[Tasks]
Name: "neovim"; Description: "{cm:Neovim}"; Flags: unchecked

[Files]
#emit Get("nvim", "https://github.com/neovim/neovim/releases/download/v0.13.0/nvim-win64.zip", "9d740f043722c2c400d36d8ca3fd2e56b8b4438c2dc52e4070111a91194537b8", 41000000)
#emit Get("neovide", "https://github.com/neovide/neovide/releases/download/0.17.7/neovide-windows-x86_64.zip", "8197e69de0f667faad6fc56b18458bed2175e9217a8e88bd6551b170102fc615", 27000000)
#emit Get("node", "https://nodejs.org/dist/v22.23.5/node-v22.23.5-win-x64.zip", "4a191082e9706866830379d577d2cc8a50c776fcd9436a8d061b063ed0d9a0e3", 100000000)
#emit Get("ripgrep", GH + "/BurntSushi/ripgrep/releases/download/16.0.0/ripgrep-16.0.0-x86_64-pc-windows-msvc.zip", "f418ae83e63046a94a7b5f3a44bf3a169f66e689164856ecee02547131c73931", 5000000)
#emit Get("fd", GH + "/sharkdp/fd/releases/download/v10.5.2/fd-v10.5.2-x86_64-pc-windows-msvc.zip", "7edac75ef96b7e9a01ebb251a21ee86ea365a09adcfb865f1ec3346a906153b6", 4000000)
#emit Get("fzf", GH + "/junegunn/fzf/releases/download/v0.76.0/fzf-0.76.0-windows_amd64.zip", "5d6a8aa923a912ca29e06e954387f7fae12db33e65d8b3600e370c2657763c42", 5000000)
#emit Get("chafa", "https://hpjansson.org/chafa/releases/static/chafa-1.18.3-1-x86_64-windows.zip", "3d7b43cab1c9d9116024ab48664db8910e3eabf0912720828d5e7ad1b80194fa", 7000000)
#emit Get("usql", GH + "/xo/usql/releases/download/v0.22.2/usql-0.22.2-windows-amd64.zip", "133f065d7cac3f94a86f27ed4ed4a3969cfcc4dea6ba5c292e5cf601fd749284", 124000000)
#emit Get("codelldb", GH + "/vadimcn/codelldb/releases/download/v1.12.3/codelldb-win32-x64.vsix", "a916e509308dac817732f63ca604a8b93ed29cd16f38a2fa9f0b64ed58e8f51a", 138000000)
#emit Get("js-debug", GH + "/microsoft/vscode-js-debug/releases/download/v1.151.0/js-debug-dap-v1.151.0.tar.gz", "e106f4b93e28240a6d02587709c9b243b866f0fa4a2db3fc44d6e7f69bef27d4", 3000000)
#emit Get("fonte", GH + "/ryanoasis/nerd-fonts/releases/download/v3.5.1/NerdFontsSymbolsOnly.zip", "fdca3682534f6f65e1ccb2345b0362ccf67d9b8eca7c8025330946e93e2473bc", 5000000)
; Only for who has no git
#emit Get("git", GH + "/git-for-windows/git/releases/download/v2.56.1.windows.2/MinGit-2.56.1.2-64-bit.zip", "e9a9cad9be796c049d2bf709aadb728d85615011675b8e0c67548bda66f30d28", 100000000)
; The config, and the colors of each language, by neovim\build.ps1
Source: "..\dist\neovim\config\*"; DestDir: "{app}\neovim\config"; Tasks: neovim; Check: WithNeovim; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\dist\neovim\site\*"; DestDir: "{app}\neovim\site"; Tasks: neovim; Check: WithNeovim; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\dist\neovim\LICENCAS.txt"; DestDir: "{app}\neovim"; Tasks: neovim; Check: WithNeovim; Flags: ignoreversion
Source: "..\neovim\prepare.lua"; DestDir: "{app}\neovim"; Tasks: neovim; Check: WithNeovim; Flags: ignoreversion
; Metal has this one inside itself, and Neovide needs it installed
Source: "..\neovim\fonts\IBMPlexMono-Regular.ttf"; DestDir: "{autofonts}"; FontInstall: "IBM Plex Mono"; Tasks: neovim; Check: WithNeovim; Flags: onlyifdoesntexist uninsneveruninstall
Source: "..\neovim\fonts\IBMPlexMono-Medium.ttf"; DestDir: "{autofonts}"; FontInstall: "IBM Plex Mono Medium"; Tasks: neovim; Check: WithNeovim; Flags: onlyifdoesntexist uninsneveruninstall
Source: "{app}\neovim\fonte\SymbolsNerdFontMono-Regular.ttf"; DestDir: "{autofonts}"; FontInstall: "Symbols Nerd Font Mono"; Tasks: neovim; Check: WithNeovim; Flags: external onlyifdoesntexist uninsneveruninstall skipifsourcedoesntexist

[Icons]
Name: "{autoprograms}\{cm:NeovimIcon}"; Filename: "{app}\metal.exe"; Parameters: "--nvim"; IconFilename: "{app}\neovim\neovide\neovide.exe"; Tasks: neovim

[UninstallDelete]
; What came from outside. The config, which may have been changed, stays
Type: filesandordirs; Name: "{app}\neovim"
Type: filesandordirs; Name: "{localappdata}\metal-nvim-data\site"

[Code]
var
  Asked: TStringList;

{ When metal updates itself (src/update.rs) Neovim stays as it is: a download that failed would leave
  metal without its new version, and a slow one the person without a taskbar }
function WithNeovim: Boolean;
begin
  Result := WizardIsTaskSelected('neovim') and (ExpandConstant('{param:REOPEN|0}') <> '1');
end;

{ What is already there, in the same version, doesn't come again }
function Needs(Name, Sha: String): Boolean;
var
  Before: AnsiString;
begin
  Result := WithNeovim and not (LoadStringFromFile(WizardDirValue + '\neovim\' + Name + '\.versao', Before) and (String(Before) = Sha));
  if Result and (Name = 'git') then
    Result := FileSearch('git.exe', GetEnv('PATH')) = '';
  if Result then begin
    if Asked = nil then
      Asked := TStringList.Create;
    if Asked.IndexOf(Name + '=' + Sha) < 0 then
      Asked.Add(Name + '=' + Sha);
  end;
end;

{ Only after all the files are in place }
procedure WriteVersions;
var
  I, At: Integer;
  Dir: String;
begin
  if Asked <> nil then
    for I := 0 to Asked.Count - 1 do begin
      At := Pos('=', Asked[I]);
      Dir := ExpandConstant('{app}\neovim\') + Copy(Asked[I], 1, At - 1);
      if DirExists(Dir) then
        SaveStringToFile(Dir + '\.versao', Copy(Asked[I], At + 1, 64), False);
    end;
end;

function NeovimIsOpen: Boolean;
var
  Exe: String;
  Handle: TFileStream;
begin
  Result := False;
  Exe := WizardDirValue + '\neovim\neovide\neovide.exe';
  if FileExists(Exe) then
    try
      Handle := TFileStream.Create(Exe, fmOpenReadWrite);
      Handle.Free;
    except
      Result := True;
    end;
end;

procedure PrepareNeovim;
var
  Base: String;
  Code: Integer;
begin
  Base := ExpandConstant('{app}\neovim');
  WriteVersions;
  WizardForm.StatusLabel.Caption := CustomMessage('NeovimPreparing');
  WizardForm.FilenameLabel.Caption := '';
  if not Exec(Base + '\nvim\nvim-win64\bin\nvim.exe', '-l "' + Base + '\prepare.lua" "' + Base + '"', Base, SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    SuppressibleMsgBox(FmtMessage(CustomMessage('NeovimFailed'), [Base + '\instalar.log']), mbError, MB_OK, IDOK);
end;
