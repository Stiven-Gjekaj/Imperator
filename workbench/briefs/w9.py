# A restore while a game runs, and while a complete game is on the board.
exec(open('workbench/briefs/w1.py').read().split("def two():")[0].replace("'w1'","'w9'").replace('9451','9501').replace("w1_","w9_"));a.close()
import sqlite3
f=B+'w9.imperator'
if os.path.exists(f): os.remove(f)
def start(port,n):
    global a,d
    d=fresh(n);a=App(port,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M,'IMPERATOR_SILENT':'1','IMPERATOR_PICK':f});time.sleep(2)
    a.act('Two people','RadioButton');down();a.act('Play','Button');time.sleep(.7)
db=lambda: sqlite3.connect(d+'/library.db').execute('select id,result,length from games').fetchall()
def one():
    start(9502,'w9a')
    for m in 'f2f3 e7e5 g2g4 d8h4'.split(): mv(m[:2],m[2:])
    time.sleep(.5);print('first',db());a.act('Library','Tab');time.sleep(.3);a.act('Save all data','Button');time.sleep(1);print(os.path.exists(f))
step('one',one);a.close()
def restore():
    a.act('Library','Tab');time.sleep(.3);a.act('Read all data','Button');time.sleep(.5);a.key('Enter');time.sleep(1.5);a.act('Play','Tab');time.sleep(.4)
def running():
    start(9503,'w9b');mv('e2','e4');mv('e7','e5');time.sleep(.4);print('before',db());restore();print('restored',db());a.shot('w9_run');mv('g1','f3');time.sleep(.6);print('after a move',db())
step('running',running);a.close()
def over():
    start(9504,'w9c')
    for m in 'e2e4 f7f6 d2d4 g7g5 d1h5'.split(): mv(m[:2],m[2:])
    time.sleep(.5);print('before',db());restore();print('restored',db());a.shot('w9_over')
step('over',over);a.close()
