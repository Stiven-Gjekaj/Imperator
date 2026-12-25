# The bot online: a local game first, a lost connection, a full game, and the stop.
import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t14.py').read().split('f=Fake(')[0];exec(src)
import chess,sqlite3
f=Fake(9772,title='BOT',delay=.02,init=60);d='/private/tmp/claude-501/s/287471830613/scratchpad/data_li2';shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump({"welcomed":True,"li_level":2600,"li_fastest":1},open(d+'/settings.json','w'))
a=App(9391,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_LICHESS':'9772'})
def page(): a.act('Lichess','Tab');time.sleep(.5)
try:
    time.sleep(3);page();a.put('The token','lip_OnlyForATest');a.act('Connect','Button');time.sleep(1);a.act('Go online','Button');until(lambda:f.events,10,'stream');time.sleep(.5)
    a.act('Play','Tab');time.sleep(.5);a.shot('lj0')
    a.scroll(900);time.sleep(.2);print([k for k in a.buttons()]);a.act('Play','Button');time.sleep(1.5);a.shot('lj1');page();a.shot('lj2');f.ask('whileAAA','Akeem');time.sleep(.7);print('refused while local',any('whileAAA/decline' in x for x in f.log))
    a.act('Play','Tab');time.sleep(.4);a.act('Resign','Button');time.sleep(.4);a.shot('lj3')
    a.key('Enter');time.sleep(.5);a.shot('lj3')
    time.sleep(.7);f.ask('fullAAAA','Akeem');print('accept',until(lambda:'fullAAAA' in f.games,10));g=f.games['fullAAAA']
    until(lambda:len(g.b.move_stack)>=8,60);print('drop');
    for q in g.q: q.put(None)
    n=len(g.q);print('again',until(lambda:len(g.q)>n,30,'new stream'))
    print('end',until(lambda:g.status!='started',110,'end'),g.status,g.winner,len(g.b.move_stack),g.t);time.sleep(1.5);a.shot('lj4')
    f.ask('stopAAAA','Rosa');until(lambda:'stopAAAA' in f.games,10);g=f.games['stopAAAA'];until(lambda:len(g.b.move_stack)>=4,30);page();a.act('Stop now','Button');time.sleep(.4);a.shot('lj5');a.key('Enter');time.sleep(1.5);a.shot('lj6')
    a.act('Go online','Button');k=len(g.b.move_stack);print('finds again',until(lambda:len(g.b.move_stack)>k+1,20));time.sleep(.5);a.shot('lj7')
except Exception as e: print('FAIL',repr(e)[:500]);a.shot('lj_fail');print(texts(a)[-40:])
finally:
    a.close();print('\n'.join(x for x in f.log if '/move/' not in x));print(sqlite3.connect(d+'/library.db').execute('select source,white,black,result,reason,length,site,running from games').fetchall())
