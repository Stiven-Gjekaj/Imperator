# Two people: a full game to mate with a promotion, flip, blindfold, and the menu. Then the bot: draw offer, premove, odds, Chess960.
exec(open('workbench/briefs/budget.py').read());exec(open('workbench/briefs/drive.py').read())
import sqlite3
d=fresh('w1');a=App(9451,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M,'IMPERATOR_SILENT':'1'});time.sleep(3)
def down(n=8):
    for _ in range(n): a.scroll(400)
def mv(x,y): a.click(x);a.click(y);time.sleep(.15)
def step(n,f):
    try: f()
    except Exception as e: print(n,'FAIL',repr(e)[:300]);a.shot('w1_'+n+'_fail')
def two():
    a.act('Two people','RadioButton');down();a.act('Play','Button');time.sleep(.7)
    for m in 'a2a4 b7b5 a4b5 a7a6 b5a6 c7c6 a6a7 c8b7'.split(): mv(m[:2],m[2:])
    a.shot('w1_before');mv('a7','b8');time.sleep(.3);a.shot('w1_promote');print('promote',[k for k in a.buttons() if len(k.split(' ')[0])!=2][:12])
step('two',two)
def rest():
    b=a.buttons();q=[k for k in b if 'nightly' in k or k.lower().startswith(('knight','queen'))];print(q)
    a.act('Knight' if any('Knight' in k for k in b) else 'knight','Button');time.sleep(.3);a.shot('w1_after')
    a.act('Turn the board','Button');time.sleep(.3);a.shot('w1_flip');a.act('Turn the board','Button')
    for m in 'd8a5 e2e4 a8b8 d1h5 b8a8 f1c4 a5d8 h5f7'.split(): mv(m[:2],m[2:])
    time.sleep(.5);a.shot('w1_mate')
step('rest',rest)
a.close();print(sqlite3.connect(d+'/library.db').execute('select source,result,reason,length from games').fetchall())
