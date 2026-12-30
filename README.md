# Rustle · 0.3.0

DAW desktop em Rust para Windows x64. Primeira versão de desenvolvimento. O aplicativo funciona localmente e não exige conta. A consulta de atualizações usa o GitHub.

[Baixar instalador](https://github.com/rique207/Rustle/releases/latest/download/Rustle-Setup-x64.exe) · [Versões](https://github.com/rique207/Rustle/releases)

![Playlist e Mixer](Playlist.png)

## Novidades da 0.3.0

- Novo projeto pede uma pasta. A sessão começa sem pistas. O áudio fica incorporado e também em Samples como WAV estéreo de 32 bits float. A exclusão de pista (Ctrl + Delete) remove os clipes e efeitos, preservando a cópia no disco.
- O menu Janelas destaca a Playlist, Biblioteca, Inspetor e grupo de editores em janelas independentes. Feche a janela para fixar novamente. A escala padrão é 75%.
- Clique no nome do efeito para abrir a interface original. Use o menu à esquerda do slot para mover, substituir ou abrir Parâmetros e automação. Auto cria uma curva linear por parâmetro na aba Automação. O processamento é por bloco. As curvas ainda não são clipes móveis na Playlist.
- O formato RUSTLE03 abre projetos das versões anteriores. Se quiser preservar o arquivo antigo, faça uma cópia antes de editar. O salvamento automático atualiza o arquivo aberto.


- Abra F1 para os atalhos. Use o botão do meio para arrastar, Ctrl + roda para aproximar e Shift + roda para navegar ou reordenar cabeçalhos. P desenha, B pinta, C corta, D apaga. Passe sobre o clip para ajustar os dois fades nos cantos e o ganho no ponto inferior.
- F2 edita nome e cor. No Mixer, ST controla a abertura. Selecione a pista ou Master e clique em Inserir efeito ou F8. Escolha um VST3 confiável. Ao reabrir um projeto, clique em cada efeito descarregado para reativá-lo. Os estados são salvos no projeto. A monitoração de gravação usa FX nativos.
- Rustle FX inclui EQ de três bandas e controles de voz. Rustle Keys oferece quatro timbres. A engrenagem oferece temas e a barra superior mostra Atualizações.
- As imagens ilustram a versão 0.2.0.

## Primeira sessão

1. Execute o instalador. Ele instala por usuário, inclui um desinstalador e registra a extensão .rustle. O pacote ainda não tem certificado Authenticode.
2. A sessão inicial é vazia. Em Arquivo, a demo “Luz de néon” tem nove pistas em 16 compassos, com síntese e samples originais. A Playlist fica acima do Mixer. F5 amplia o arranjo ou restaura o painel inferior. SONG toca o projeto completo. PAT ouve o pattern escolhido junto com o primeiro pattern dos outros instrumentos de síntese, com duração arredondada para compassos inteiros. Clique no botão para alternar. Pressione Espaço para tocar ou pausar. O quadrado para e volta ao começo. Arraste o BPM ou clique para digitar.
3. No Channel Rack, clique para criar ou apagar um step. Clique direito em um step ativo para editar intensidade, duração, pan, probabilidade e repetições. Clique no nome do instrumento na biblioteca para ouvir. O botão + adiciona uma pista.
4. Na Playlist, as ferramentas Desenhar, Cortar e Apagar atuam conforme a grade SNAP. Use Inspetor para ver as propriedades da seleção. Clique na régua para posicionar o cursor. Clique no vazio da pista para inserir o pattern selecionado. Arraste o clip para mover, clique direito para apagar e dê dois cliques para abrir o Piano Roll. Selecione um clip para ajustar ganho e fades, dividir ou duplicar. Para aplicar outro pattern, selecione-o no painel inferior e use Aplicar ao clip.
5. No Piano Roll, clique para criar ou selecionar, arraste para mover e use a borda direita para mudar a duração. Clique direito para apagar. Os botões +6 e -6 deslocam o registro. Acorde cria uma tríade menor a partir da seleção. Há automação de volume e de parâmetros VST3.
6. Arraste arquivos WAV ou MIDI para a sessão ou use Arquivo. Na biblioteca, escolha uma pasta e clique em um WAV para ouvir até seis segundos. Dê dois cliques para importar. A seleção de pastas não é recursiva.
7. No Mixer, clique no nome do canal para abrir os efeitos à direita. Arraste o botão giratório para alterar o pan e use o fader para alterar o volume. Clique duas vezes para restaurar o controle. M silencia e S isola. O inspetor mostra controles da pista e efeitos em ordem fixa. Room é uma ambiência curta por realimentação. O filtro é passa-baixas. O master limita por recorte em ±1. Deixe folga de nível.
8. Para gravar, escolha a entrada na engrenagem e confira a duração em compassos. Use fones se ativar monitoramento. Por padrão o take é limpo. Os efeitos de monitoramento ou impressão usam os ajustes da pista selecionada no início da captura. Use o círculo vermelho para iniciar e parar. A gravação termina no fim da sessão e cria outra pista. Salve antes de fechar.
9. Ctrl S salva o projeto com os samples incorporados. Ctrl O abre. Ctrl Z e Ctrl Y desfazem e refazem. F6, F7 e F9 alternam os editores. Ctrl E exporta WAV mono ou estéreo em PCM 16/24 ou float 32, com opções de normalização, cauda e arquivos separados. A exportação MIDI pelo menu inclui notas dos instrumentos, sem imprimir os efeitos.
10. O salvamento cria uma cópia .bak da versão anterior. O app verifica mudanças a cada quatro segundos fora da gravação, com o mouse solto. Recuperar autosave acessa a cópia de emergência local. Evite editar em duas instâncias ao mesmo tempo.

## Atualizações

A Rustle consulta a release estável mais recente na abertura e a cada cinco minutos com o app aberto. Baixa o pacote e sua assinatura, verifica Ed25519 e avisa na janela. Quando a sessão estiver parada, salva e sem exportação em curso, inicia uma contagem de 30 segundos. É possível adiar ou exigir clique nas configurações. A instalação silenciosa reinicia o app. Reabra o projeto salvo após o reinício. Requer curl.exe do Windows e acesso ao GitHub. Não envie arquivos pessoais para o repositório.

## Limites desta versão

- Saída e entrada WASAPI compartilhado em ponto flutuante, na frequência padrão da saída. A entrada deve aceitar essa taxa. O driver pode recusar ou ajustar o buffer. Sem ASIO, WASAPI exclusivo, medição de latência de hardware ou compensação de gravação.
- Suporte experimental a efeitos VST3 estéreo de 64 bits em processos separados, com compensação da latência inicial reportada. Sem garantia para todos os plugins. Sem instrumentos VST, VST2, CLAP, AAX, AU ou LV2. A correção cromática de voz é experimental.
- Sem roteamento por buses, sidechain, time stretching independente, MIDI ao vivo, take lanes, gravação multipista simultânea, recuperação de gravações interrompidas, medição LUFS ou true peak. A sessão usa 4/4 e BPM fixo. O áudio usa reprodução por interpolação linear. O histórico e os samples ficam na memória. Os efeitos reiniciam seu estado em edições. WAV e MIDI são os formatos atuais. Abra apenas projetos de origem confiável.
- A janela possui painéis redimensionáveis. Atalhos configuráveis e demais ferramentas avançadas ainda não estão disponíveis. Não use como única cópia de uma sessão crítica.




