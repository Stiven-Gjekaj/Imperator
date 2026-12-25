exec(open('workbench/briefs/w5.py').read().split("def endgame():")[0].replace("'w5'","'w6'").replace('9471','9472').replace("w5_","w6_"))
def role():
    for r in ('Button','RadioButton','Tab','Switch','TextInput','ListItem','Slider'):
        try:
            for k,(h,e) in a.buttons(r).items():
                if e.get('hasFocus') or e.get('focused'): return r,k
        except KeyError: pass
from PIL import Image
def board_px():
    a.shot('w6_t');return Image.open(B+'w6_t.png').convert('RGB').crop((183,78,767,662)).tobytes()
def kb():
    a.act('Two people','RadioButton');down();a.act('Play','Button');time.sleep(.8)
    x=board_px()
    for n in range(1,30):
        a.key('Tab');time.sleep(.1)
        if board_px()!=x: print('board after tabs',n);break
    a.shot('w6_cur');cur[0]=chess.E2
    b=chess.Board()
    for m in 'f2f3 e7e5'.split(): keymove(chess.Move.from_uci(m));time.sleep(.2)
    a.shot('w6_k1')
    a.key('m');time.sleep(.3);a.shot('w6_type')
    for ch in 'g4': a.key(ch)
    a.key('Enter');time.sleep(.5);a.shot('w6_back')
    keymove(chess.Move.from_uci('d8h4'));time.sleep(.6);a.shot('w6_kend')
step('kb',kb)
def practise():
    a.act('Training','Tab');time.sleep(.5);a.put('Find an op','Caro');time.sleep(.5);down(10);a.act([k for k in a.buttons('ListItem') if 'Caro' in k][0],'ListItem');a.act('Practise','Button');time.sleep(3);a.shot('w6_prac')
    b=[k for k in a.buttons('Text')][:30];print(b)
def relay():
    a.act('Play a friend','Tab');time.sleep(.5);down(10);a.shot('w6_relay');print(list(a.buttons('TextInput')))
a.close();sf.quit()
