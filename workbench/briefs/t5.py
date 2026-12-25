import sys;sys.path.insert(0,'workbench/briefs')
from t4 import *
S=B+'game.pgn'
open(S,'w').write('''[Event "Club"]
[White "Ana"]
[Black "Bo"]
[WhiteElo "1500"]
[BlackElo "1480"]
[Date "2026.05.06"]
[TimeControl "300+0"]
[Result "1-0"]

1. e4 { [%clk 0:05:00] } e5 { [%clk 0:04:58] } 2. Nf3 { [%clk 0:04:58] } Nc6 { [%clk 0:04:55] } 3. Bc4 { [%clk 0:04:50] } Nd4 { [%clk 0:04:40] } 4. Nxe5 { [%clk 0:04:20] } Qg5 { [%clk 0:04:35] } 5. Nxf7 { [%clk 0:04:15] } Qxg2 { [%clk 0:04:33] } 6. Rf1 { [%clk 0:04:10] } Qxe4+ { [%clk 0:04:30] } 7. Be2 { [%clk 0:04:00] } Nf3# { [%clk 0:04:28] } 0-1
''')
def roles(a): 
    for r in ('Button','Tab','RadioButton','ListItem','TextInput','Switch'):
        try: print(r,[k[:40] for k in a.buttons(r)][:40])
        except Exception as e: print(r,str(e)[:80])
def press(a,name,role):
    h=a.buttons(role)[name][0];a.call2('click_element',{'elementHandle':h,'button':'Left','action':'SingleClick'})
def tap(a,start):
    for r in ('Button','ListItem','RadioButton','Tab','Switch'):
        try: f=[k for k in a.buttons(r) if k.startswith(start)]
        except Exception: continue
        if f: return press(a,f[0],r)
    raise KeyError(start)
def lib(a):
    a.shot('a0');press(a,'Library','Tab');time.sleep(.5);a.shot('a1');press(a,'Open a PGN file','Button');time.sleep(1);a.shot('a2')
    roles(a)
    if 1:
        tap(a,'Ana');time.sleep(.3);a.shot('a3');a.click('Open');time.sleep(1);a.shot('a4');press(a,'Coach','RadioButton');time.sleep(.3);a.shot('a5')
        t0=time.time();a.click('Review this game');time.sleep(1);a.shot('a6');time.sleep(6);a.shot('a7');roles(a)
        time.sleep(1);press(a,'Library','Tab');time.sleep(.5);press(a,'Statistics','RadioButton');time.sleep(.5);a.shot('a8')
def opp(a):
    a.shot('b0');tap(a,'Bruno');time.sleep(.3);a.shot('b1');a.click('Make your own');time.sleep(.5);a.shot('b2');roles(a)
def ed(a):
    time.sleep(.4);a.act('More choices');a.scroll(900);a.act('Position');a.scroll(900);a.shot('c9');a.act('Editor');time.sleep(.4);a.shot('c0');roles(a);a.act('Black queen','ListItem');a.act('Empty e4');a.shot('c1')
if __name__=='__main__':
    os.environ['IMPERATOR_PICK']=S
    import threading
    for f,n,p,pr in ((lib,'lib',9331,{'name':'Ana'}),(opp,'opp',9332,{}),(ed,'ed',9333,{'scheme':2})):
        if len(sys.argv)<2 or n in sys.argv[1:]:
            try: run(n,p,pr,f)
            except Exception as e: print(n,'FAIL',repr(e)[:300])
