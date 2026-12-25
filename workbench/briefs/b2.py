exec(open('workbench/briefs/budget.py').read())
def foot(p): 
    o=subprocess.run(['footprint','-p',str(p)],capture_output=True,text=True).stdout
    return [l.strip() for l in o.splitlines() if 'Footprint' in l or 'phys_footprint' in l][:3]
for m,port in ((M,9431),(os.path.abspath('models'),9432)):
    d=fresh('bud');a=App(port,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':m});time.sleep(4);print(os.path.basename(m),ps(a.p.pid)[0]/1024,foot(a.p.pid))
    if m==M:
        print(list(a.buttons())[-8:],list(a.buttons('RadioButton'))[:20],list(a.buttons('Tab')));a.act('White','RadioButton');a.act('Start','Button');time.sleep(2);a.shot('b2')
        a.click('e2');a.click('e4');time.sleep(8);a.shot('b3');print('game',ps(a.p.pid)[0]/1024,foot(a.p.pid))
        c=cpu(a.p.pid);w=time.time();time.sleep(20);print('in a game, a person thinks: percent',(cpu(a.p.pid)-c)/(time.time()-w)*100)
    a.close()
