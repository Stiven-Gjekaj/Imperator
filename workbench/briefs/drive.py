import sys,os,subprocess,time,json,base64,urllib.request
class App:
    def __init__(s,port=9321,env=None,args=()):
        e=dict(os.environ,SLINT_MCP_PORT=str(port),SLINT_BACKEND='headless',**(env or {}));s.port=port
        s.log=open(f'/private/tmp/claude-501/s/287471830613/scratchpad/app{port}.log','w')
        s.p=subprocess.Popen(['target/smoke/debug/imperator',*args],env=e,stdout=s.log,stderr=s.log)
        for _ in range(100):
            try: s.w=s.call('list_windows')['windowHandles'][0];break
            except Exception: time.sleep(.1)
        s.n=0
    def raw(s,t,a=None):
        r=urllib.request.Request(f'http://127.0.0.1:{s.port}/mcp',json.dumps({'jsonrpc':'2.0','id':1,'method':'tools/call' if t!='?' else 'tools/list','params':{'name':t,'arguments':a or {}} if t!='?' else {}}).encode(),{'Content-Type':'application/json','Accept':'application/json, text/event-stream'})
        x=urllib.request.urlopen(r,timeout=30).read().decode()
        if not x.lstrip().startswith('{'): x=''.join(l[5:] for l in x.splitlines() if l.startswith('data:'))
        x=json.loads(x)
        if 'error' in x: raise RuntimeError(x['error'])
        return x['result']
    def call(s,t,a=None):
        r=s.raw(t,a)
        if r.get('isError'): raise RuntimeError(r)
        for i in r['content']:
            if i['type']=='text': return json.loads(i['text'])
            if i['type']=='image': return i['data']
    def shot(s,name):
        r=s.raw('take_screenshot',{'windowHandle':s.w})
        for i in r['content']:
            if i['type']=='image':
                p=f'/private/tmp/claude-501/s/287471830613/scratchpad/{name}.png';open(p,'wb').write(base64.b64decode(i['data']));print(p);return
        print(str(r)[:300])
    def ids(s,i): return s.call('find_elements_by_id',{'windowHandle':s.w,'elementsId':i})['elements' if False else 'elementHandles']
    def close(s): s.p.terminate();s.p.wait()

KEY={'Left':'\uf702','Right':'\uf703','Up':'\uf700','Down':'\uf701','Enter':'\n','Esc':'\x1b','Tab':'\t'}
def key(s,k): s.call2('dispatch_key_event',{'windowHandle':s.w,'text':KEY.get(k,k),'eventType':'PressAndRelease'})
def call2(s,t,a):
    r=s.raw(t,a)
    if r.get('isError'): raise RuntimeError(r)
    return r
def buttons(s,role='Button'):
    p=s.call('get_window_properties',{'windowHandle':s.w})
    f=s.call('query_element_descendants',{'elementHandle':p['rootElementHandle'],'findAll':True,'queryStack':[{'matchDescendants':True},{'matchElementAccessibleRole':role}]})
    out={}
    for h in f.get('elementHandles',[]) if isinstance(f,dict) else f:
        e=s.call('get_element_properties',{'elementHandle':h});out.setdefault(e.get('accessibleLabel') or e.get('accessibleValue') or '',(h,e))
    return out
def sq(s,name):
    for k,(h,e) in s.buttons().items():
        if k.split(' ')[0]==name: return h,e
def center(e):
    p,z=e['absolutePosition'],e['size'];return {'x':p['x']+z['width']/2,'y':p['y']+z['height']/2}
def drag(s,a,b,button='Left',mod=None):
    h,_=s.sq(a);_,e=s.sq(b)
    s.call2('drag_element',dict({'elementHandle':h,'button':button,'target':center(e)},**({'modifiers':mod} if mod else {})))
def click(s,name,button='Left'):
    h=s.sq(name)[0] if len(name)==2 else s.buttons()[name][0]
    s.call2('click_element',{'elementHandle':h,'button':button,'action':'SingleClick'})
for f in (key,call2,buttons,sq,drag,click): setattr(App,f.__name__,f)
def act(s,start,role=None):
    """Use the accessibility action: it also works below the visible part of a page."""
    for r in ([role] if role else ('Button','ListItem','RadioButton','Tab','Switch','Checkbox')):
        try: f=[v for k,v in s.buttons(r).items() if k.startswith(start)]
        except KeyError: continue
        if f: s.call2('invoke_accessibility_action',{'elementHandle':f[0][0],'action':'Default_'});time.sleep(.25);return
    raise KeyError(start)
def put(s,start,text):
    for k,(h,e) in s.buttons('TextInput').items():
        if k.startswith(start): s.call2('set_element_value',{'elementHandle':h,'value':text});time.sleep(.2);return
    raise KeyError(start)
def scroll(s,d):
    s.call2('dispatch_pointer_scroll',{'windowHandle':s.w,'position':{'x':640,'y':500},'deltaX':0,'deltaY':-d});time.sleep(.2)
for f in (act,put,scroll): setattr(App,f.__name__,f)
