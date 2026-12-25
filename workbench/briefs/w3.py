exec(open('workbench/briefs/w1.py').read().split("def two():")[0].replace("'w1'","'w3'").replace('9451','9453').replace("w1_","w3_"))
E0={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M,'IMPERATOR_SILENT':'1','IMPERATOR_PICK':B+'forty.pgn'}
def opening():
    global a
    a.act('White','RadioButton');a.act('5+3','RadioButton');down();a.act('More choices','Button');time.sleep(.3);down();a.act('Opening','RadioButton');time.sleep(.3);down()
    a.put('Find an op','Najdorf');time.sleep(.6);a.shot('w3_find');print(list(a.buttons('ListItem')));a.act(list(a.buttons('ListItem'))[0],'ListItem');down();a.act('Play','Button');time.sleep(2);a.shot('w3_open')
    print(list(a.buttons())[-14:])
    mv('c1','g5');time.sleep(5);a.shot('w3_reply');a.act('Take back','Button');time.sleep(.5);a.shot('w3_back')
    mv('f1','e2');time.sleep(1);a.close();a=App(9454,env=E0);time.sleep(3);a.shot('w3_again');time.sleep(3);a.shot('w3_again2')
step('opening',opening)
def after():
    if 'Continue the game' in a.buttons(): a.act('Continue the game','Button');time.sleep(4);a.shot('w3_cont')
    a.act('Resign','Button');time.sleep(.3);a.key('Enter');time.sleep(.6);a.act('Play again','Button');time.sleep(1.5);a.shot('w3_same')
step('after',after)
a.close();print(sqlite3.connect(d+'/library.db').execute('select source,white,black,result,reason,length from games').fetchall())
