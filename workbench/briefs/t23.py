# The test language: each text must be in brackets.
import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('from lichess')[0];exec(src)
import re
S='/private/tmp/claude-501/s/287471830613/scratchpad/';d=S+'data_xx';shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump({"welcomed":True,"language":"xx"},open(d+'/settings.json','w'))
a=App(9398,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1'})
seen={}
def look(where):
    for r in ('Text','Button','RadioButton','Tab','Switch','ListItem','TextInput','Slider','Checkbox'):
        try: b=a.buttons(r)
        except Exception: continue
        for k in b:
            if re.search('[A-Za-z]{3}',k) and '[' not in k: seen.setdefault(k,where)
def go(n,r='Tab'): a.act('['+n,r);time.sleep(.4);look(n)
try:
    time.sleep(2);look('play');a.act('[Make your own');time.sleep(.3);look('maker');a.act('[Back','Button')
    for p in ('Library','Training','Play a friend','Lichess bot','Screen player','Settings'): go(p)
    for p in ('Board','Sounds','Keys','You','Network','Program'): go(p,'Button')
    a.shot('xx1')
    a.act('[Report','Button') if any(k.startswith('[Report') for k in a.buttons()) else None;time.sleep(.3);look('report');a.key('Esc')
    a.key('?');time.sleep(.4);look('commands');a.key('Esc')
    go('Play');a.act('[Two people','RadioButton');a.act('[More','Button');time.sleep(.3);look('more');a.act('[Play]','Button');time.sleep(1)
    for m in ('f2f3','e7e5','g2g4','d8h4'): a.drag(m[:2],m[2:]);time.sleep(.5);look('game')
    a.shot('xx2');a.act('[Coach','RadioButton');time.sleep(.5);look('coach');go('Library');a.act('[Statistics','RadioButton');time.sleep(.5);look('statistics');a.shot('xx3')
except Exception as e: print('FAIL',repr(e)[:500],list(a.buttons())[:20])
finally: a.close()
for k,w in seen.items(): print(w,'|',k[:110])
