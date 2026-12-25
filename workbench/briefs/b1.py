exec(open('workbench/briefs/budget.py').read())
t=[]
for i in range(6):
    d=fresh('bud');s=time.time();a=App(9420+i,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M});a.raw('take_screenshot',{'windowHandle':a.w});t.append(time.time()-s)
    if i<5: a.close()
print('start to the first picture',[round(x,3) for x in t])
time.sleep(4);c=cpu(a.p.pid);w=time.time();time.sleep(30);print('idle percent',(cpu(a.p.pid)-c)/(time.time()-w)*100,'rss MB',ps(a.p.pid)[0]/1024)
a.act('Play','Button');time.sleep(3);a.shot('b1');print('rss in a game',ps(a.p.pid)[0]/1024)
c=cpu(a.p.pid);w=time.time();time.sleep(20);print('idle in a game percent',(cpu(a.p.pid)-c)/(time.time()-w)*100)
a.close()
