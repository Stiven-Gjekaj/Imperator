import sys;sys.path.insert(0,'workbench/briefs')
from drive import *
import shutil,threading,sqlite3
B='/private/tmp/claude-501/s/287471830613/scratchpad/'
def start(n,port,prefs,src=None,puz=False):
    d=B+'data_t'+n;shutil.rmtree(d,ignore_errors=True)
    if src: shutil.copytree(B+src,d)
    else: os.makedirs(d)
    json.dump(dict({"welcomed":True},**prefs),open(d+'/settings.json','w'))
    if puz: os.link(B+'puzzles/lichess_db_puzzle.csv.zst',d+'/lichess_db_puzzle.csv.zst')
    return App(port,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1'}),d
def names(a):
    out=[]
    for r in ('Text','Button'):
        try: out+=[k for k in a.buttons(r) if k and not (len(k.split(' ')[0])==2 and k[1:2].isdigit())]
        except KeyError: pass
    return out
def home(a): a.act('Training','Tab');time.sleep(1)
def own(n,port):
    a,d=start(n,port,{},'data_game')
    try:
        c=sqlite3.connect(d+'/library.db');p=json.loads(sqlite3.connect(B+'data_tlich/library.db').execute('select json from cards limit 1').fetchone()[0]) if 0 else json.load(open(B+'card.json'));p['source']={'own':{'ply':3,'played':'e5f6','explanations':[]}};c.execute("insert into cards(name,game,version,json,step,due) values('1-3',1,1,?,0,0)",(json.dumps(p),));c.commit();c.close()
        home(a);a.shot('tr_own0');a.act('Solve','Button');time.sleep(.7);a.shot('tr_own1')
        a.act('Hint','Button');a.act('Hint','Button');a.shot('tr_own2')
        for _ in range(6):
            try: a.act('Show the move','Button');time.sleep(.3)
            except KeyError: break
        a.shot('tr_own3');print(n,names(a)[:30]);time.sleep(.5)
        print(sqlite3.connect(d+'/library.db').execute('select id,name,due,substr(json,1,0) from cards').fetchall()[:4])
        a.act('Open the game','Button');time.sleep(1);a.shot('tr_own4')
    except Exception as e: print(n,'FAIL',repr(e)[:400]);a.shot('tr_fail_'+n)
    finally: a.close()
def lich(n,port):
    a,d=start(n,port,{},None,True)
    try:
        home(a);a.shot('tr_li0');t=time.time();a.act('Solve ten','Button')
        while time.time()-t<20:
            try: a.buttons()['Hint'];break
            except KeyError: time.sleep(.05)
        print(n,'search s',round(time.time()-t,2));a.shot('tr_li1')
        for i in range(10):
            for _ in range(8):
                if 'Show the move' not in a.buttons(): break
                a.act('Show the move','Button')
            if i==0: a.shot('tr_li2');print(n,names(a)[:30])
            a.act('Next','Button')
        a.shot('tr_li3');print(sqlite3.connect(d+'/library.db').execute('select count(*) from cards').fetchall(),json.load(open(d+'/settings.json')).get('puzzle_line'))
    except Exception as e: print(n,'FAIL',repr(e)[:400]);a.shot('tr_fail_'+n)
    finally: a.close()
def op(n,port):
    a,d=start(n,port,{'scheme':2})
    try:
        time.sleep(4);home(a);a.put('Find an opening','Italian Game');time.sleep(.3);a.act('Italian Game','ListItem');a.act('Practise','Button');time.sleep(1)
        a.drag('e2','e4');time.sleep(1.5);a.shot('tr_op1');a.drag('d2','d4');time.sleep(1.5);a.shot('tr_op2');print(n,names(a)[:30])
        a.act('From the start','Button');time.sleep(.8)
        for m in (('e2','e4'),('g1','f3'),('f1','c4'),('d2','d3')): a.drag(*m);time.sleep(1.5)
        a.shot('tr_op3');a.act('Play on','Button');time.sleep(1);a.shot('tr_op4');a.act('Training','Tab');time.sleep(.8);a.shot('tr_op5')
    except Exception as e: print(n,'FAIL',repr(e)[:400]);a.shot('tr_fail_'+n)
    finally: a.close()
def guess(n,port):
    a,d=start(n,port,{})
    try:
        time.sleep(4);home(a);t=time.time();a.act('Guess five','Button');time.sleep(.3);a.shot('tr_gu0')
        while time.time()-t<60 and not any('Question' in k for k in names(a)): time.sleep(.3)
        print(n,'questions s',round(time.time()-t,1));a.shot('tr_gu1');print(n,names(a)[:30])
        a.act('Stop the lesson','Button');time.sleep(.5)
        a.act('The bridge','ListItem') ;time.sleep(1.5);a.shot('tr_dr1');a.act('Training','Tab');time.sleep(.5);a.shot('tr_dr2')
    except Exception as e: print(n,'FAIL',repr(e)[:400]);a.shot('tr_fail_'+n)
    finally: a.close()
ts=[threading.Thread(target=f,args=(f.__name__,9370+i)) for i,f in enumerate((own,lich,op,guess))]
for t in ts: t.start()
for t in ts: t.join()
