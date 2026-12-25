exec(open('workbench/briefs/w1.py').read().split("def two():")[0].replace("'w1'","'w2'").replace('9451','9452').replace("w1_","w2_"))
def new(): 
    a.act('New','Button');time.sleep(.5)
def resign(): a.act('Resign','Button');time.sleep(.3);a.key('Enter');time.sleep(.6)
def bot(who='White'):
    a.act('Play a bot','RadioButton');a.act(who,'RadioButton')
def labels(): return [k for k in a.buttons() if len(k.split(' ')[0])==2 and k[1].isdigit()]
def draw():
    bot();print('switches',list(a.buttons('Switch')));down();a.act('More choices','Button');time.sleep(.3);down();print('switches',list(a.buttons('Switch')),list(a.buttons('RadioButton')));a.shot('w2_more')
    down();a.act('Play','Button');time.sleep(.6);mv('e2','e4');a.act('Offer a draw','Button');time.sleep(.5);a.shot('w2_draw')
    # the premove: a move while the bot thinks
    time.sleep(4)
    print('moves',[k for k in a.buttons() if k.endswith(' ') or len(k)<6][-12:])
step('draw',draw)
def pre():
    mv('d2','d3');a.click('g1');a.click('f3');a.shot('w2_pre');time.sleep(6);a.shot('w2_pre2');resign();a.shot('w2_resign');new()
step('pre',pre)
def odds():
    bot();down();a.act('Chess960','RadioButton');time.sleep(.2);down()
    a.act('Blindfold','Switch');down();a.act('Play','Button');time.sleep(1);a.shot('w2_960');resign();new()
    bot();down();a.act('Usual','RadioButton');a.act('Blindfold','Switch');down();r=list(a.buttons('RadioButton'));print(r);a.act([k for k in r if 'ueen' in k][0],'RadioButton');down();a.act('Play','Button');time.sleep(1);a.shot('w2_odds');resign();new()
step('odds',odds)
def ladder():
    bot();down();a.act('A draw','RadioButton') if 'A draw' in a.buttons('RadioButton') else None
    a.act('Ladder','Switch');time.sleep(.2);a.shot('w2_ladder');down();a.act('Play','Button');time.sleep(1);a.shot('w2_ladder2')
step('ladder',ladder)
a.close();print(sqlite3.connect(d+'/library.db').execute('select source,white,black,result,reason,length from games').fetchall());print(open(d+'/settings.json').read()[:900])
