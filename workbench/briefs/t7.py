import sys;sys.path.insert(0,'workbench/briefs')
from t5 import *
import threading,shutil
def go(n,port,prefs,name,ext,extra=None):
    d=B+'data_x'+n;shutil.rmtree(d,ignore_errors=True);shutil.copytree(B+'data_game',d);json.dump(prefs,open(d+'/settings.json','w'))
    out=B+'out.'+ext
    if os.path.exists(out): os.remove(out)
    a=App(port,env={'IMPERATOR_DATA':d,'IMPERATOR_PICK':out,'IMPERATOR_SILENT':'1'})
    try:
        time.sleep(3);a.act('Library','Tab');time.sleep(.5);a.act('Ana','ListItem');time.sleep(.3);a.click('Open');time.sleep(.8)
        if extra: return extra(a,n)
        a.act('Export','Button');time.sleep(.3);a.act(name,'Button');time.sleep(.3)
        a.shot('f_'+n);a.act('Save','Button');t=time.time()
        while not os.path.exists(out) and time.time()-t<40: time.sleep(.1)
        print(n,'file',os.path.exists(out) and os.path.getsize(out),round(time.time()-t,1),'s');time.sleep(.5);a.shot('g_'+n)
    except Exception as e: print(n,'FAIL',repr(e)[:300])
    finally: a.close()
def look(a,n): a.shot('p_'+n)
def small(a,n):
    print([t['name'] for t in a.raw('?')['tools']])
    a.shot('p_'+n)
T=[('low',9356,{'panel':2,'zoom':1.5,'scheme':2},'','x',look),('two',9357,{'panel':2},'','x',look),('lef',9358,{'panel':1,'zoom':1.2},'','x',look)]
ts=[threading.Thread(target=go,args=x) for x in T]
for t in ts: t.start()
for t in ts: t.join()
