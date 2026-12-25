import sys;sys.path.insert(0,'workbench/briefs')
from t9 import *
a=start('fa',9361,{'name':'Ana'});b=start('fb',9362,{'name':'Bo','scheme':2});c=start('fc',9363,{'name':'Cy'})
try:
    time.sleep(2)
    for x in (a,b,c): x.act('Play a friend','Tab')
    time.sleep(.4);a.act('White','RadioButton');a.scroll(700);a.act('30 s','RadioButton');a.act('Make an invite');time.sleep(1.5)
    inv=[k for k in a.buttons('Text') if len(k)>80]
    a.act('Copy the invite to watch');w=subprocess.run(['pbpaste'],capture_output=True,text=True).stdout
    b.put('Paste',inv[0]);b.act('Join','Button');time.sleep(1.5);b.act('Play','Button');time.sleep(1)
    c.put('Paste',w);c.act('Join','Button');time.sleep(1);c.shot('i0');a.shot('i1')
    play(a,'e2','e4');play(b,'e7','e5');t=time.time();b.close()
    for i in range(60):
        time.sleep(1)
        if any('connection is lost' in k for k in a.buttons('Text')): print('lost after',round(time.time()-t));break
    a.shot('i2');time.sleep(max(0,33-(time.time()-t)));c.shot('i3')
    time.sleep(max(0,80-(time.time()-t)));a.shot('i4')
except Exception as e: import traceback;traceback.print_exc()
finally: a.close();b.close();c.close()
