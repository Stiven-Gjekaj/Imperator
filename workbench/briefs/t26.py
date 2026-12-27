# The personality: the page, a game at the table, and a game on the screen.
import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('from lichess')[0];exec(src)
exec(open('workbench/briefs/t14.py').read().split('import Fake')[1].split('f=Fake(')[0])
import sqlite3
S='/private/tmp/claude-501/s/287471830613/scratchpad/';d=S+'data_persona';shutil.rmtree(d,ignore_errors=True);os.makedirs(d)
json.dump({"welcomed":True,"sc_speed":5.0,"sc_clock":0,"sc_side":0,"side":0,"human_time":False,"level":1500},open(d+'/settings.json','w'))
def person():
    db=sqlite3.connect(f'file:{d}/library.db?mode=ro',uri=True)
    r=db.execute("select json from documents where kind='persona'").fetchone();db.close();return json.loads(r[0])
# The list of notes can change while the script reads it.
def said(text):
    try: return any(text in k for k in texts(a))
    except RuntimeError: return False
def page(a,name):
    a.act('Settings','Tab');time.sleep(.3);a.act('Imperator','Button');time.sleep(2.5);a.shot(name)
a=App(9395,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_SCREEN':'black'})
try:
    time.sleep(3);page(a,'pe0');p0=person();print('born',p0['seed'],p0['games'])
    a.act('Play','Tab');time.sleep(.4);[a.scroll(900) for _ in range(3)];time.sleep(.3);a.act('Play','Button');time.sleep(1.5)
    for m in (('a2','a3'),('h2','h3'),('b2','b3'),('g2','g3'),('d2','d3')):
        n=time.time();a.drag(*m);time.sleep(1.5)
    a.shot('pe1');a.act('Resign','Button');time.sleep(.3);a.key('Enter')
    until(lambda:person()['games']==1,20,'learning');p1=person();print('form',round(p1['form'],1),'scores',len(p1['scores']),'lean moved',p1['lean']!=p1['core'],'same core',p1['core']==p0['core'])
    page(a,'pe2')
    a.act('Screen player','Tab');time.sleep(.5)
    a.act('Learn a different board','Button');time.sleep(.3);a.act('Take the picture','Button')
    until(lambda:'The boards are equal' in a.buttons(),15,'picture');a.act('The boards are equal','Button');time.sleep(.3)
    a.put('The name of the board','Mine');a.act('Save','Button');time.sleep(.5);a.scroll(900);a.act('Each player','Switch');a.act('Start','Button')
    print('screen game',until(lambda:said('The game is over'),240,'end'));a.shot('pe3');a.scroll(-3000);a.act('Stop','Button')
    print('learned',until(lambda:person()['games']==2,30,'screen learning'))
    page(a,'pe4');a.scroll(900);a.act('Forget its games','Button');time.sleep(.3);a.key('Enter');time.sleep(1.5);p=person();print('forgot',p['games'],p['seed']==p0['seed'])
    a.act('Make a new person','Button');time.sleep(.3);a.shot('pe5');a.key('Enter');time.sleep(2);p=person();print('new',p['seed']!=p0['seed']);a.shot('pe6')
except Exception as e: print('FAIL',repr(e)[:500]);a.shot('pe_fail');print(texts(a)[-40:])
finally: a.close()
