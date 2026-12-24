# KiTTY em Rust

Cliente SSH, Telnet, TCP puro (Raw) e serial, em português do Brasil e inglês, com temas escuro e claro. Reescrita independente inspirada no KiTTY 0.76, de Cyril Dupont, que nasceu do PuTTY, de Simon Tatham. Não é uma versão oficial de nenhum dos dois.

- **Windows 10 e 11 (64 bits):** plataforma principal. Abra `kitty.exe`; não precisa instalar.
- **Ubuntu 26.04 (64 bits):** instala por pacote `.deb`. Veja o que muda em [Linux](#linux).
- **Android 13 ou mais novo (arm64):** instala por `.apk`. Veja o que muda em [Android](#android).

## O que ele faz

- Abas, sessões salvas em pastas, com cor, busca e anotações
- **Salvar Favorito:** botão direito na aba guarda o servidor, o usuário e a senha
- Senha, teclado interativo, chaves OpenSSH e `.ppk`, Pageant e agente do Windows
- Conferência da identidade do servidor, com aviso quando ela muda
- Painel de arquivos (SFTP) para enviar e baixar
- Túneis locais, remotos e dinâmicos (SOCKS5); conexão por proxy SOCKS5 ou HTTP
- Janelas gráficas do servidor na sua tela (encaminhamento X11, como o `ssh -X`), no Linux e no [Android](#programas-gráficos-no-android-x11). Ligue por sessão, em Túneis, e apenas em servidores confiáveis: quem controla o servidor pode ver a tela e o teclado de outros programas X11 abertos. O servidor precisa de `X11Forwarding yes` e do `xauth` instalado
- Comandos ao conectar, roteiro de login, comandos rápidos, anti-ociosidade
- Reconexão automática quando a conexão cai
- Registro da sessão em arquivo, codificações UTF-8, Windows-1252 e CP850
- Importação de sessões do KiTTY e do PuTTY (as senhas não vêm junto)

## Primeiros passos

1. Digite `usuario@servidor` na tela inicial e clique em **Conectar**.
2. Na primeira vez, confira a impressão digital do servidor.
3. Para guardar, clique com o botão direito na aba e escolha **Salvar Favorito**.

**Idioma e tema:** engrenagem no alto, à direita > **Aparência e idioma**.

**MikroTik ou switch antigo que recusa a conexão:** edite a sessão e ligue **Aceitar algoritmos antigos** em **Autenticação**.

## Onde ficam os dados

| Situação | Pasta |
|---|---|
| Windows | `%APPDATA%\KiTTY-Rust` |
| Linux | `~/.config/KiTTY-Rust` |
| Portátil | pasta `dados` ao lado do executável, se ela existir |

Arquivos: `configuracoes.json`, `sessoes.json` e `servidores-conhecidos.json`.

No Windows, as senhas são cifradas pelo próprio sistema (DPAPI) e só abrem na mesma conta, no mesmo computador. Uma cópia de `sessoes.json` levada para outra máquina mantém as sessões, mas pede as senhas de novo.

No Linux, elas ficam no cofre de senhas do sistema (GNOME Keyring, KWallet ou outro compatível com o Secret Service), e `sessoes.json` guarda só um identificador. Se o cofre estiver trancado, o sistema pede a senha dele. Excluir a sessão ou remover a senha também a apaga do cofre.

Atenção: respostas do **roteiro de login** ficam sem cifra.

## Atalhos

| Ação | Teclas |
|---|---|
| Nova conexão / nova sessão salva | Ctrl+Shift+T / Ctrl+Shift+N |
| Fechar aba / reiniciar sessão | Ctrl+Shift+W / Ctrl+Shift+R |
| Próxima aba / anterior | Ctrl+Tab / Ctrl+Shift+Tab |
| Copiar / colar | Ctrl+Shift+C / Ctrl+Shift+V |
| Aumentar / diminuir / restaurar fonte | Ctrl+= / Ctrl+- / Ctrl+0 |
| Rolar o histórico | Shift+Page Up / Shift+Page Down |
| Abrir link | Ctrl+clique |
| Menu do terminal | Ctrl+botão direito |
| Executar roteiro local | Ctrl+F2 |
| Arquivos do servidor | Ctrl+F3 |
| Registrar em arquivo | Shift+F5 |
| Enviar para a bandeja | Ctrl+F6 |
| Sempre visível | Ctrl+F7 |
| Escrever comando | Ctrl+F8 |
| Proteger o teclado | Ctrl+F9 |
| Enrolar a janela | Ctrl+F12 |
| Mostrar ou esconder sessões | Ctrl+Shift+B |
| Configurações | Ctrl+, |
| Tela cheia | Alt+Enter |
| Comandos rápidos | Ctrl+Shift+F1 a F12, à sua escolha |

## Linha de comando

    kitty.exe -load "Nome da sessão"
    kitty.exe usuario@servidor -P 2222 -i C:\chaves\id_ed25519
    kitty.exe -telnet 192.168.0.2

No Linux instalado pelo pacote, o comando é `kitty-rust`, com as mesmas opções.

| Opção | Efeito |
|---|---|
| `-load NOME` | abre uma sessão salva (pode repetir) |
| `-ssh` `-telnet` `-raw` `-serial` | protocolo |
| `-P PORTA` | porta |
| `-l USUARIO` | usuário |
| `-i ARQUIVO` | chave privada |
| `-cmd TEXTO` | comando ao conectar (`\n` separa linhas) |
| `-pw SENHA` | senha; fica visível para outros programas do computador, prefira o favorito |

## Compilar

Precisa do Rust 1.95 ou mais novo: https://rustup.rs

### Android

```bash
rustup target add aarch64-linux-android
./empacotar-apk.sh --instalar    # compila e instala no celular ligado por USB
```

O script funciona no Linux e não usa o Gradle. Precisa do Rust pelo [rustup](https://rustup.rs), do SDK do Android em `~/Android/Sdk`, de um JDK 17 ou mais novo e do comando `zip`. No Windows, a saída é o WSL, ainda não testado.

#### Preparar com o Android Studio

O [Android Studio](https://developer.android.com/studio) serve para instalar as ferramentas e editar o código. **O botão Run dele não compila este projeto**, porque não há arquivos do Gradle: quem compila é o `empacotar-apk.sh`.

1. No Android Studio, abra **More Actions > SDK Manager** (ou **Tools > SDK Manager**, com um projeto aberto).
2. Em **SDK Platforms**, marque o Android mais novo (API 36 ou acima).
3. Em **SDK Tools**, marque **Android SDK Build-Tools**, **NDK (Side by side)** e **Android SDK Platform-Tools**. Clique em **Apply**.
4. Abra a pasta do projeto em **File > Open** e, embaixo, a aba **Terminal**.
5. No celular, ligue a **Depuração USB** nas opções do desenvolvedor, conecte o cabo e aceite o aviso.
6. No terminal, rode os dois comandos acima.

O APK sai na pasta do projeto, como `kitty-rust_<versão>_arm64.apk`.

| Se precisar | Use antes do comando |
|---|---|
| SDK em outra pasta | `ANDROID_HOME=/caminho/do/Sdk` |
| O JDK que vem no Android Studio | `JAVA_HOME=/caminho/do/android-studio/jbr` |
| APK para o emulador | `KITTY_ARCH=x86_64`, depois de `rustup target add x86_64-linux-android` |
| Compilar com pouco disco | `CARGO_TARGET_DIR=/outra/pasta` |

Para ver as mensagens do programa, use a aba **Logcat** e filtre por `br.app.kittyrust`.

**Guarde o arquivo `~/.android/debug.keystore`.** Ele assina o APK. Sem ele, a versão nova só instala depois de desinstalar a antiga, e isso apaga sessões e senhas.

| No computador | No Android |
|---|---|
| Botão direito na aba | Toque longo, ou **...** na barra de baixo |
| Selecionar com o mouse | Segure o dedo no texto e arraste |
| Ctrl + roda do mouse | Pinça |
| Bandeja | Sessões em segundo plano, com notificação |
| Sempre visível | **...** > **Janela flutuante** |
| Porta COM | Adaptador USB serial, com cabo OTG |
| Pasta de downloads | `Download/KiTTY` |

O que não existe no Android: Pageant e ssh-agent, enrolar a janela, transparência e importação direta do KiTTY instalado (use a pasta portátil). Para abrir janelas gráficas do servidor, veja [Programas gráficos no Android](#programas-gráficos-no-android-x11).

Limites: se a conexão cair com o programa em segundo plano, ela volta quando você abrir o programa. Fechar o programa na lista de recentes encerra as sessões. Desinstalar apaga sessões e senhas.

#### Programas gráficos no Android (X11)

O KiTTY traz a janela do servidor até o celular, mas quem a desenha é outro app, o **XServer XSDL**. Conferido no Motorola Edge 50 Ultra com Android 17 e o `xcalc`.

**Preparar, uma vez só:**

1. Instale o [XServer XSDL](https://play.google.com/store/apps/details?id=x.org.server) pela Play Store.
2. No KiTTY, edite a sessão, abra **Túneis** e ligue **Abrir aqui os programas gráficos do servidor**.
3. No servidor, confira se há `X11Forwarding yes` no `/etc/ssh/sshd_config` e se o `xauth` está instalado.

O Termux **não é necessário**. Ele é um terminal Linux para Android, e só serve para rodar programas no próprio celular. Ignore os comandos que a tela azul do XServer XSDL mostra: o KiTTY já faz a ligação com o servidor.

**Usar:**

1. Abra o ícone **XServer XSDL** e espere a tela azul. Não use o ícone **Xfce4**: ele exige o Termux e impede o servidor X de iniciar.
2. Conecte no KiTTY. Se já estava conectado, use **...** > **Reiniciar sessão**.
3. Rode o programa com `&` no fim, para liberar o terminal: `xcalc &`
4. Volte ao XServer XSDL. A janela aparece lá, não no KiTTY.
5. Ao terminar, feche o XServer XSDL. Isso também encerra os programas gráficos abertos nele.

**Se não funcionar:**

| O que aparece | O que fazer |
|---|---|
| `Can't open display:`, sem nada depois | O servidor não recebeu o X11. Veja a linha cinza "Janelas gráficas (X11)" logo após conectar |
| "nenhum servidor X respondeu neste aparelho" | Abra o XServer XSDL, espere a tela azul e reinicie a sessão |
| "o servidor recusou" | Confira o `X11Forwarding yes` e o `xauth`. Se estiverem certos, o IPv6 pode estar desligado no servidor: use `AddressFamily inet` no `sshd_config` e reinicie o serviço `ssh` |
| Nenhuma linha cinza | Ligue a opção em **Túneis** e reinicie a sessão. `sudo su`, `tmux` e `screen` também podem perder o `DISPLAY` |
| O comando parece travado | O XServer XSDL pausa em segundo plano. Passe para ele, que o programa continua |
| `Cannot convert string ... to type FontStruct` | Só avisa que faltam fontes no XServer XSDL. O programa abre mesmo assim |
| Janela muito pequena | Reduza a resolução nas configurações do XServer XSDL (não testado) |

Para conferir, rode `echo $DISPLAY`: o normal é algo como `localhost:10.0`.

**Segurança:** use só com servidores confiáveis. O XServer XSDL também oferece conexão pela rede, então não o deixe aberto em Wi-Fi público.

## O que não foi trazido do KiTTY original

SSH-1, Rlogin, SUPDUP, ZModem, encaminhamento X11 no Windows, GSSAPI/Kerberos, impressão, imagem de fundo, integração com ADB e Cygwin, o editor de texto e o servidor de chat escondidos, e as ferramentas separadas (klink, kscp, kageant).

## Mais documentação

- [ARQUITETURA.md](ARQUITETURA.md): como o código está organizado e por quê
- [CHANGELOG.md](CHANGELOG.md): o que mudou
- [CLAUDE.md](CLAUDE.md): instruções para o Claude Code

## Licença

MIT, em `LICENSE`. As licenças das fontes e dos ícones estão em `assets/fonts`.
# KiTTY-Rust-Ubuntu
# KiTTY-Rust-Android
