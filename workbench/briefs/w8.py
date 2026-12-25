# Opening practice, played to the end of a line. The shown answers come from the hint text.
exec(open('workbench/briefs/w5.py').read().split("def endgame():")[0].replace("'w5'","'w8'").replace('9471','9491').replace("w5_","w8_"))
def practise():
    a.act('Training','Tab');time.sleep(.5);a.put('Find an op','Caro');time.sleep(.5);down(10)
    a.act([k for k in a.buttons('ListItem') if 'Caro' in k][0],'ListItem');a.act('Practise','Button');time.sleep(3);a.shot('w8_a')
    for n in range(6):
        b=board();t=[k for k in a.buttons('Text') if k and len(k)<120];print(n,b.board_fen(),t[-12:])
        flip=False
        b.turn=False if any('lack to move' in k or 'You play Black' in k for k in t) else True
        m=sf.play(b,chess.engine.Limit(depth=10)).move;print(m);a.click(chess.square_name(m.from_square));a.click(chess.square_name(m.to_square));time.sleep(2)
        if n==0: a.shot('w8_b')
    a.shot('w8_c')
step('practise',practise)
a.close();sf.quit()
