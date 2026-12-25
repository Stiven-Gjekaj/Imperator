import sys;sys.path.insert(0,'workbench/briefs');src=open('workbench/briefs/t12.py').read().split(' def names')[0].split('def names')[0];exec(src)
from lichess import Fake
def texts(a):
    out=[]
    for r in ('Text','Button'):
        try: out+=[k for k in a.buttons(r) if k and not(len(k.split(' ')[0])==2 and k[1:2].isdigit())]
        except KeyError: pass
    return out
def until(f,s=30,what=''):
    t=time.time()
    while time.time()-t<s:
        if f(): return round(time.time()-t,1)
        time.sleep(.1)
    raise RuntimeError('no '+(what or 'answer'))
f=Fake(9771);B2='/private/tmp/claude-501/s/287471830613/scratchpad/'
d=B2+'data_li';shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump({"welcomed":True},open(d+'/settings.json','w'))
a=App(9390,env={'IMPERATOR_DATA':d,'IMPERATOR_SILENT':'1','IMPERATOR_LICHESS':'9771'})
try:
    time.sleep(3);a.act('Lichess','Tab');time.sleep(.5);a.shot('li0')
    a.put('The token','lip_OnlyForATest');a.act('Connect','Button');time.sleep(1);a.shot('li1')
    a.act('Make it a bot','Button');time.sleep(.3);a.shot('li2')
    print('inputs',list(a.buttons('TextInput')))
    a.put('','Bot0');print([k for k in a.buttons()][-6:]);a.act('Yes','Button') if 'Yes' in a.buttons() else a.act('OK','Button')
    time.sleep(1);a.shot('li3');a.act('Go online','Button');until(lambda:f.events,10,'stream');time.sleep(.5)
    f.ask('ratedAAA','Rosa',rated=True);time.sleep(.6);f.ask('casualAA','Akeem')
    print('accept',until(lambda:'casualAA' in f.games,10));g=f.games['casualAA'];g.takeback_at=6;g.offer_at=10
    print('ten moves',until(lambda:len(g.b.move_stack)>=12,60));a.shot('li4')
    f.ask('busyAAAA','Late');time.sleep(.5)
    g.end('resign','white');time.sleep(1.5);a.shot('li5')
    a.act('Lichess','Tab');time.sleep(.5);a.shot('li6')
    a.scroll(900);a.scroll(900);time.sleep(.3);a.shot('li6b');a.act('Find bots','Button');time.sleep(1);a.scroll(900)
    a.shot('li7');a.act('Challenge Betabot','Button');print('own',until(lambda:'mineAAAA' in f.games,10));time.sleep(2);a.act('Lichess','Tab');time.sleep(.4);a.scroll(-3000);a.act('Stop after','Button');a.shot('li8')
    g=f.games['mineAAAA'];until(lambda:len(g.b.move_stack)>=4,30);g.end('resign','black');time.sleep(1.5);a.shot('li9')
except Exception as e: print('FAIL',repr(e)[:500]);a.shot('li_fail');print(texts(a)[:40])
finally:
    a.close();print('\n'.join(f.log))
