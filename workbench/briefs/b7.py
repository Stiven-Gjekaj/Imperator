# The time of one bot move, from "go" to "bestmove", for the engine for other programs.
import chess,chess.engine,time,os,statistics as st,random
M='/private/tmp/claude-501/s/287471830613/scratchpad/mod16'
e=chess.engine.SimpleEngine.popen_uci(['target/release/imperator-uci'],env=dict(os.environ,IMPERATOR_MODELS=M))
print([k for k in e.options])
for elo in (1500,2000,2400,2800):
    e.configure({'UCI_Elo':elo})
    random.seed(3);b=chess.Board();t=[]
    for i in range(60):
        if b.is_game_over(): b=chess.Board()
        s=time.time();m=e.play(b,chess.engine.Limit(time=60)).move;t.append((time.time()-s)*1000);b.push(m)
    print(elo,'p50 %.1f p95 %.1f'%(st.median(t),sorted(t)[56]))
e.quit()
