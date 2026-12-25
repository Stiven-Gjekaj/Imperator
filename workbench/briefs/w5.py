exec(open('workbench/briefs/w1.py').read().split("def two():")[0].replace("'w1'","'w5'").replace('9451','9471').replace("w1_","w5_"))
import chess,chess.engine,glob
sf=chess.engine.SimpleEngine.popen_uci([p for p in glob.glob('models/stockfish/**/*',recursive=True) if os.access(p,os.X_OK) and os.path.isfile(p)][0])
def board():
    b=chess.Board(None)
    P={'pawn':1,'knight':2,'bishop':3,'rook':4,'queen':5,'king':6}
    for k in a.buttons():
        w=k.split()
        if len(w)>=3 and w[2].strip(',') in P: b.set_piece_at(chess.parse_square(w[0]),chess.Piece(P[w[2].strip(',')],w[1]=='white'))
    return b
cur=[None]
def keymove(m):
    for s in (m.from_square,m.to_square): go(s);a.key('Enter');time.sleep(.05)
def go(s):
    if cur[0] is None: cur[0]=chess.E4
    while cur[0]!=s:
        f,r=chess.square_file(cur[0]),chess.square_rank(cur[0]);F,R=chess.square_file(s),chess.square_rank(s)
        k='Right' if F>f else 'Left' if F<f else 'Up' if R>r else 'Down';a.key(k)
        cur[0]+={'Right':1,'Left':-1,'Up':8,'Down':-8}[k]
def endgame():
    a.act('Training','Tab');time.sleep(.5);down(10);a.shot('w5_train');print([k for k in a.buttons('ListItem')][:12])
    a.act('Two rooks','ListItem');time.sleep(1.5);a.shot('w5_start')
    for n in range(40):
        b=board();b.turn=True
        if not b.king(False): print('no king',b);break
        m=sf.play(b,chess.engine.Limit(depth=14)).move;b.push(m);a.click(chess.square_name(m.from_square));a.click(chess.square_name(m.to_square))
        if b.is_checkmate(): print('mate after',n+1);break
        t=time.time()
        while time.time()-t<25:
            time.sleep(.3);c=board()
            if c.board_fen()!=b.board_fen(): break
    time.sleep(1.2);a.shot('w5_end')
step('endgame',endgame)
def guess():
    a.act('Training','Tab');time.sleep(.5);down(10);a.act('Guess five','Button');time.sleep(2);a.shot('w5_guess')
    for n in range(5):
        b=board();t=[k for k in a.buttons('Text')];b.turn=any('White' in k for k in t)
        m=sf.play(b,chess.engine.Limit(depth=8)).move;a.click(chess.square_name(m.from_square));a.click(chess.square_name(m.to_square));time.sleep(2.5)
        if n==0: a.shot('w5_guess1')
        nx=[k for k in a.buttons() if k.startswith(('Next','Finish'))];print(nx)
        if nx: a.act(nx[0],'Button');time.sleep(2)
    a.shot('w5_guess5')
step('guess',guess)
a.close();sf.quit()
