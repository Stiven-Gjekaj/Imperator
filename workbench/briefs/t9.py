import sys;sys.path.insert(0,'workbench/briefs')
from t4 import *
import shutil
os.environ['IMPERATOR_SILENT']='1';os.environ['IMPERATOR_LOCAL']='1'
def start(n,port,prefs):
    d=B+'data_'+n;shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump(dict({'welcomed':True},**prefs),open(d+'/settings.json','w'))
    return App(port,env={'IMPERATOR_DATA':d})
def mv(a,m): a.key('m') if 0 else None
def play(a,f,t): a.drag(f,t);time.sleep(.5)
if __name__=='__main__':
    a=start('fa',9361,{'name':'Ana'});b=start('fb',9362,{'name':'Bo','scheme':2})
    try:
        time.sleep(3)
        for x in (a,b): x.act('Play a friend','Tab')
        time.sleep(.4);a.shot('g0');a.act('White','RadioButton');a.scroll(700);a.act('30 s','RadioButton');a.act('Make an invite');time.sleep(2);a.shot('g1')
        inv=[k for k in a.buttons('Text') if len(k)>80];print(len(inv),len(inv[0]) if inv else '')
        b.put('Paste',inv[0]);b.act('Join','Button');time.sleep(2);b.shot('g2');a.shot('g3')
        b.act('Play','Button');time.sleep(1.5);a.shot('g4');b.shot('g5')
        play(a,'e2','e4');play(b,'e7','e5');play(a,'g1','f3');time.sleep(.5);b.act('Offer a draw');time.sleep(.5);a.shot('g6');b.shot('g7')
        a.act('Decline');a.act('Chat','RadioButton');a.put('Write','Good luck!') ;a.shot('g8')
        b.act('Resign');b.act('Resign');time.sleep(1);b.shot('g9')
        ids=sorted(b.buttons());print(ids[:30])
    finally: a.close();b.close()
