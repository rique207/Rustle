# Rustle · 0.1.1

DAW desktop em Rust para Windows x64. Primeira versão de desenvolvimento. O aplicativo funciona localmente e não exige conta. A consulta de atualizações usa o GitHub.

[Baixar instalador](https://github.com/rique207/Rustle/releases/latest/download/Rustle-Setup-x64.exe) · [Versões](https://github.com/rique207/Rustle/releases)

![Playlist e Mixer](Playlist.png)

## Primeira sessão

1. Execute o instalador. Ele instala por usuário, inclui um desinstalador e registra a extensão .rustle. O pacote ainda não tem certificado Authenticode.
2. A sessão inicial “Luz de néon” tem nove pistas em 16 compassos, com síntese e samples originais. A Playlist fica acima do Mixer. F5 amplia o arranjo ou restaura o painel inferior. SONG toca o projeto completo. PAT ouve o pattern escolhido junto com o primeiro pattern dos outros instrumentos de síntese, com duração arredondada para compassos inteiros. Clique no botão para alternar. Pressione Espaço para tocar ou pausar. O quadrado para e volta ao começo. Arraste o BPM ou clique para digitar.
3. No Channel Rack, clique para criar ou apagar um step. Clique direito em um step ativo para editar intensidade, duração, pan, probabilidade e repetições. Clique no nome do instrumento na biblioteca para ouvir. O botão + adiciona uma pista.
4. Na Playlist, as ferramentas Desenhar, Cortar e Apagar atuam conforme a grade SNAP. Use Inspetor para ver as propriedades da seleção. Clique na régua para posicionar o cursor. Clique no vazio da pista para inserir o pattern selecionado. Arraste o clip para mover, clique direito para apagar e dê dois cliques para abrir o Piano Roll. Selecione um clip para ajustar ganho e fades, dividir ou duplicar. Para aplicar outro pattern, selecione-o no painel inferior e use Aplicar ao clip.
5. No Piano Roll, clique para criar ou selecionar, arraste para mover e use a borda direita para mudar a duração. Clique direito para apagar. Os botões +6 e -6 deslocam o registro. Acorde cria uma tríade menor a partir da seleção. A automação é de volume por pista, com interpolação linear.
6. Arraste arquivos WAV ou MIDI para a sessão ou use Arquivo. Na biblioteca, escolha uma pasta e clique em um WAV para ouvir até seis segundos. Dê dois cliques para importar. A seleção de pastas não é recursiva.
7. No Mixer, clique no nome do canal para abrir os efeitos à direita. Arraste o botão giratório para alterar o pan e use o fader para alterar o volume. Clique duas vezes para restaurar o controle. M silencia e S isola. O inspetor mostra controles da pista e efeitos em ordem fixa. Room é uma ambiência curta por realimentação. O filtro é passa-baixas. O master limita por recorte em ±1. Deixe folga de nível.
8. Para gravar, escolha a entrada na engrenagem e confira a duração em compassos. Use fones se ativar monitoramento. Por padrão o take é limpo. Os efeitos de monitoramento ou impressão usam os ajustes da pista selecionada no início da captura. Use o círculo vermelho para iniciar e parar. A gravação termina no fim da sessão e cria outra pista. Salve antes de fechar.
9. Ctrl S salva o projeto com os samples incorporados. Ctrl O abre. Ctrl Z e Ctrl Y desfazem e refazem. F6, F7 e F9 alternam os editores. Ctrl E exporta WAV mono ou estéreo em PCM 16/24 ou float 32, com opções de normalização, cauda e arquivos separados. A exportação MIDI pelo menu inclui notas dos instrumentos, sem imprimir os efeitos.
10. O salvamento cria uma cópia .bak da versão anterior. Arquivo → Recuperar autosave abre a última cópia automática local. O intervalo é de um minuto com alterações, exceto durante a captura. Evite editar em duas instâncias ao mesmo tempo.

## Atualizações

A Rustle consulta a release estável mais recente na abertura e a cada cinco minutos com o app aberto. Baixa o pacote e sua assinatura, verifica Ed25519 e avisa na janela. Quando a sessão estiver parada, salva e sem exportação em curso, inicia uma contagem de 30 segundos. É possível adiar ou exigir clique nas configurações. A instalação silenciosa reinicia o app. Reabra o projeto salvo após o reinício. Requer curl.exe do Windows e acesso ao GitHub. Não envie arquivos pessoais para o repositório.

## Limites desta versão

- Saída e entrada WASAPI compartilhado em ponto flutuante, na frequência padrão da saída. A entrada deve aceitar essa taxa. O driver pode recusar ou ajustar o buffer. Sem ASIO, WASAPI exclusivo, medição de latência, PDC ou compensação de gravação.
- O inventário lista caminhos candidatos em pastas padrão e personalizadas. Não carrega binários nem atesta compatibilidade. Não há host VST, CLAP, AAX, AU ou LV2.
- Sem roteamento por buses, sidechain, correção vocal, time stretching independente, MIDI ao vivo, take lanes, gravação multipista simultânea, recuperação de gravações interrompidas, medição LUFS ou true peak. A sessão usa 4/4 e BPM fixo. O áudio usa reprodução por interpolação linear. O histórico e os samples ficam na memória. Os efeitos reiniciam seu estado em edições. WAV e MIDI são os formatos atuais. Abra apenas projetos de origem confiável.
- A janela possui painéis redimensionáveis. Janelas destacáveis, atalhos configuráveis e demais ferramentas avançadas ainda não estão disponíveis. Não use como única cópia de uma sessão crítica.



