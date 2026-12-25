import sys;sys.path.insert(0,'workbench/briefs')
from t9 import *
def say(*x): print(round(time.time()-T,1),*x)
def toast(a):
    return [k for k in a.buttons('Text') if k and len(k)>3][:14]
T=time.time()
a=start('fa',9361,{'name':'Ana'});b=start('fb',9362,{'name':'Bo','scheme':2});c=start('fc',9363,{'name':'Cy'})
try:
    time.sleep(2)
    for x in (a,b,c): x.act('Play a friend','Tab')
    time.sleep(.4);a.act('White','RadioButton');a.scroll(700);a.act('30 s','RadioButton')
    sl=a.buttons('Slider');h=[v for k,v in sl.items() if k.startswith('Number of')][0][0]
    a.call2('invoke_accessibility_action',{'elementHandle':h,'action':'Increment'})
    a.act('Make an invite');time.sleep(1.5)
    inv=[k for k in a.buttons('Text') if len(k)>80]
    b.put('Paste',inv[0]);b.act('Join','Button');time.sleep(1.5);b.act('Play','Button');time.sleep(1)
    play(a,'e2','e4');play(b,'e7','e5');play(a,'g1','f3')
    a.act('Take back');time.sleep(.5);b.shot('h0');b.act('Accept');time.sleep(.5);a.shot('h1')
    b.act('Chat','RadioButton');b.act('Keep as');a.act('Chat','RadioButton')
    for k,(h,e) in a.buttons('TextInput').items(): a.call2('click_element',{'elementHandle':h,'button':'Left','action':'SingleClick'})
    for ch in 'Good luck': a.key(ch)
    a.key('Enter');time.sleep(.5);b.shot('h2')
    say('restart b');b.close();time.sleep(1.5);a.shot('h3')
    b=App(9364,env={'IMPERATOR_DATA':B+'data_fb'});time.sleep(2.5);b.act('Play a friend','Tab');time.sleep(.3);b.shot('h4');b.act('Continue');time.sleep(3);b.shot('h5');a.shot('h6')
    play(a,'d2','d4');play(b,'e5','d4');b.act('Moves','RadioButton');b.act('Resign');b.key('Enter');time.sleep(.8);a.shot('h7');b.shot('h8')
    a.act('Next game');time.sleep(.3);b.shot('h9');b.act('Next game');time.sleep(1);b.shot('h10')
    play(b,'d2','d4');time.sleep(.5);a.shot('h11');a.act('Play a friend','Tab');time.sleep(.3);a.shot('h12');a.act('Leave','Button');a.key('Enter');time.sleep(1);b.shot('h13');a.shot('h14')
    b.act('Library','Tab');time.sleep(.6);b.shot('h15')
except Exception as e: import traceback;traceback.print_exc()
finally: a.close();b.close();c.close()
