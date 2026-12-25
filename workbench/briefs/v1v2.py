# The same positions, levels, and seeds for version 1 and version 2. How many moves are the same?
import chess,chess.pgn,chess.engine,random,os,sys
S='/private/tmp/claude-501/s/287471830613/scratchpad/'
M=S+'mod16';env=dict(os.environ,IMPERATOR_MODELS=M)
random.seed(5);P=[]
for f in ('pip','bruno','marek','corvin','noctara'):
    t=open(f'workbench/characters/calibration-{f}.pgn')
    for _ in range(40):
        g=chess.pgn.read_game(t)
        if not g: break
        mv=list(g.mainline_moves());n=random.randrange(2,max(3,len(mv)-2));b=g.board();[b.push(m) for m in mv[:n]];P.append(b)
E=[chess.engine.SimpleEngine.popen_uci(x,env=env,cwd=os.getcwd()) for x in (S+'v1/target/release/imperator-uci','target/release/imperator-uci')]
for L in (500,1000,1500,2000,2400,2800):
    same=0;n=0
    for i,mv in enumerate(P):
        b=mv
        if b.is_game_over(): continue
        r=[]
        for e in E:
            e.configure({'UCI_Elo':L,'Seed':i+1}) if 0 else e.configure({'UCI_Elo':L,'Seed':i+1});r.append(e.play(b,chess.engine.Limit(nodes=1) if 0 else chess.engine.Limit(time=10),game=(L,i)).move)
        n+=1;same+=r[0]==r[1]
    print(L,same,'of',n,flush=True)
for e in E: e.quit()
