# Own theme files (colour, own pieces, save, open in a new application), the change of a key, and the opening practice.
exec(open('workbench/briefs/w1.py').read().split("def two():")[0].replace("'w1'","'w7'").replace('9451','9481').replace("w1_","w7_"));a.close()
import glob,shutil
own=B+'own';shutil.rmtree(own,ignore_errors=True);os.makedirs(own)
for c in 'wb':
    for p in 'KQRBNP': shutil.copy(f'assets/pieces/pixel/{c}{p}.svg',own)
th=B+'mine.imperator-theme'
if os.path.exists(th): os.remove(th)
def start(port,data,pick):
    global a
    a=App(port,env={'IMPERATOR_DATA':data,'IMPERATOR_MODELS':M,'IMPERATOR_SILENT':'1','IMPERATOR_PICK':pick});time.sleep(2);a.act('Settings','Tab');time.sleep(.4)
def seek(t,role='Button',put=None):
    for _ in range(14):
        try:
            a.act(t,role) if put is None else a.put(t,put);return
        except KeyError: a.scroll(250)
    raise KeyError(t)
def make():
    start(9482,d,own);seek('Own files');time.sleep(1);a.shot('w7_own')
    print([k for k in a.buttons('TextInput')]);a.key('Esc');seek('Light squares','TextInput','#ffcc00');h=a.buttons('TextInput')['Light squares'][0];a.call2('click_element',{'elementHandle':h,'button':'Left','action':'SingleClick'});a.key('Enter');time.sleep(.3);a.shot('w7_color')
step('make',make)
a.close()
def save():
    start(9483,d,th);print('texts',[ (k,e.get('accessibleValue')) for k,(h,e) in a.buttons('TextInput').items()]);seek('Save this theme');time.sleep(.5);print([k for k in a.buttons('TextInput')],[k for k in a.buttons()][-6:]);a.shot('w7_ask')
    q=[k for k in a.buttons('TextInput')][-1];a.put(q,'Mine');a.key('Enter');time.sleep(1);a.shot('w7_saved');print(os.path.exists(th) and os.path.getsize(th))
step('save',save)
def key():
    a.act('Keys',None);time.sleep(.4);k=[x for x in a.buttons() if x.startswith('Change the key')];print(k[:30])
    f=[x for x in k if 'Turn' in x][0];a.act(f,'Button');time.sleep(.2);a.shot('w7_wait');a.key('z');time.sleep(.3);a.shot('w7_key')
step('key',key)
a.close()
d=fresh('w7b')
def opened():
    start(9484,d,th);seek('Open a theme');time.sleep(1);a.shot('w7_open');a.act('Play','Tab');a.act('Two people','RadioButton');down();a.act('Play','Button');time.sleep(.8);a.shot('w7_board')
step('opened',opened)
a.close()
