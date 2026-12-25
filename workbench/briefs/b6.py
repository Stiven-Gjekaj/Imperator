exec(open('workbench/briefs/budget.py').read())
d=fresh('bud');a=App(9442,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M,'IMPERATOR_SILENT':'1'});time.sleep(3)
try:
    a.act('Two people','RadioButton')
    for _ in range(6): a.scroll(400)
    a.act('Play','Button');time.sleep(1)
    T=lambda f:(lambda t:(f(),(time.time()-t)*1000)[1])(time.time())
    h={k:a.sq(k) for k in('a2','a4','h7','h5','b2','b4','g7','g5','c2','c4','f7','f5','d2','d4')}
    P=lambda k:a.call2('click_element',{'elementHandle':h[k][0],'button':'Left','action':'SingleClick'})
    S=lambda:a.raw('take_screenshot',{'windowHandle':a.w})
    print('empty calls',[round(T(lambda:a.call('list_windows')),1) for _ in range(5)],'picture',[round(T(S),1) for _ in range(5)])
    print('a click that does nothing',[round(T(lambda:P('d4')),1) for _ in range(6)])
    for x,y in(('a2','a4'),('h7','h5'),('b2','b4'),('g7','g5'),('c2','c4'),('f7','f5')):
        P(x);t=T(lambda:P(y));print(x+y,'click',round(t,1),'label now',a.call('get_element_properties',{'elementHandle':h[y][0]}).get('accessibleLabel'))
except Exception as e: print('FAIL',repr(e)[:600])
finally: a.close()
