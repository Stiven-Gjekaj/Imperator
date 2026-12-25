# The review of a game with 40 moves for each side: the first result and the end.
exec(open('workbench/briefs/budget.py').read())
import chess,chess.pgn,random,sqlite3
def until(f,s=60):
    t=time.time()
    while time.time()-t<s:
        try:
            if f(): return time.time()-t
        except RuntimeError: pass
        time.sleep(.02)
    raise RuntimeError('no answer')
import glob
n=0
for p in glob.glob(B+'**/*.pgn',recursive=True)+glob.glob('dist/**/*.pgn',recursive=True)+glob.glob('target/**/*.pgn',recursive=True)+glob.glob('workbench/**/*.pgn',recursive=True):
    g=chess.pgn.read_game(open(p))
    if g and 78<=len(list(g.mainline_moves()))<=90: n=p;break
print(n, n and len(list(g.mainline_moves())))
open(B+'forty.pgn','w').write(str(g)+'\n\n')
d=fresh('bud8')
exec(open('workbench/briefs/drive.py').read());a=App(9443,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M,'IMPERATOR_SILENT':'1','IMPERATOR_PICK':B+'forty.pgn'});time.sleep(3)
try: a.act('Library','Tab');time.sleep(.5);a.act('Open a PGN','Button');time.sleep(2)
finally: a.close()
exec(src);a=App(9444,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M,'IMPERATOR_SILENT':'1'});time.sleep(3)
def foot(p):
    o=subprocess.run(['footprint','-p',str(p)],capture_output=True,text=True).stdout
    return [l.strip() for l in o.splitlines() if 'phys_footprint' in l]
try:
    a.act('Library','Tab');time.sleep(.5);a.shot('r0');r=a.buttons('ListItem');print(list(r))
    a.call2('click_element',{'elementHandle':list(r.values())[0][0],'button':'Left','action':'DoubleClick'});time.sleep(1);a.shot('r1')
    print(list(a.buttons())[-12:],list(a.buttons('Tab')),list(a.buttons('RadioButton')))
    a.act('Coach','RadioButton');time.sleep(.5);a.shot('r1')
    print(list(a.buttons())[-12:]);b=[k for k in a.buttons() if 'eview' in k and 'Save' not in k];print(b)
    t=time.time();a.call2('invoke_accessibility_action',{'elementHandle':a.buttons()[b[0]][0],'action':'Default_'})
    time.sleep(.45);a.shot('r2')
    until(lambda:not any('You can look' in k for k in a.buttons('Text')));print('complete %.2f s'%(time.time()-t));a.shot('r3')
    print(foot(a.p.pid),[(k,ps(k)[0]/1024) for k in [int(x) for x in subprocess.run(['pgrep','-P',str(a.p.pid)],capture_output=True,text=True).stdout.split()]])
except Exception as e: print('FAIL',repr(e)[:600]);a.shot('rf')
finally: a.close()
