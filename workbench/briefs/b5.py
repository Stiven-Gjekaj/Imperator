exec(open('workbench/briefs/budget.py').read())
def foot(p):
    o=subprocess.run(['footprint','-p',str(p)],capture_output=True,text=True).stdout
    return [l.strip() for l in o.splitlines() if 'phys_footprint' in l]
def kids(p): return [int(x) for x in subprocess.run(['pgrep','-P',str(p)],capture_output=True,text=True).stdout.split()]
def all_(a,t): print(t,foot(a.p.pid),[(k,ps(k)[0]/1024) for k in kids(a.p.pid)])
d=fresh('bud');a=App(9441,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M});time.sleep(4);all_(a,'start')
a.act('White','RadioButton')
for _ in range(6): a.scroll(400)
a.act('Play','Button');time.sleep(3);a.shot('b5');
a.click('e2');a.click('e4');time.sleep(10);all_(a,'game')
c=cpu(a.p.pid);w=time.time();time.sleep(20);print('idle in a game %',(cpu(a.p.pid)-c)/(time.time()-w)*100);a.shot('b6');a.close()
