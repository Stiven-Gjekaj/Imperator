"""A fake Lichess on this computer, for the tests only."""
import json,queue,random,threading,time,urllib.parse,chess
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
VAR={"key":"standard","name":"Standard","short":"Std"}
class Fake:
    def __init__(s,port,title=None,delay=.25,init=300):
        s.title,s.delay,s.init=title,delay,init;s.events=[];s.games={};s.log=[];s.lock=threading.Lock();s.n=0;f=s
        class H(BaseHTTPRequestHandler):
            def log_message(*a): pass
            def body(h): return h.rfile.read(int(h.headers.get('content-length') or 0)).decode()
            def give(h,o,c=200):
                b=o.encode() if isinstance(o,str) else json.dumps(o).encode()
                h.send_response(c);h.send_header('Content-Length',str(len(b)));h.end_headers();h.wfile.write(b)
            def stream(h,q):
                h.send_response(200);h.end_headers()
                try:
                    while True:
                        try: x=q.get(timeout=1)
                        except queue.Empty: x=''
                        if x is None: return
                        h.wfile.write(((json.dumps(x) if x else '')+'\n').encode());h.wfile.flush()
                except OSError: pass
            def do_GET(h):
                p=h.path;f.log.append('GET '+p)
                if p=='/api/account': h.give({"id":"bot0","username":"Bot0","title":f.title,"count":{"all":0},"perfs":{}})
                elif p=='/api/stream/event':
                    q=queue.Queue();f.events.append(q)
                    for g in f.games.values():
                        if g.status=='started': q.put(g.start())
                    h.stream(q)
                elif p.startswith('/api/bot/game/stream/'): h.stream(f.games[p.split('/')[-1]].listen())
                elif p.startswith('/api/bot/online'):
                    h.give('\n'.join(json.dumps({"id":n.lower(),"username":n,"title":"BOT","perfs":{"blitz":{"games":9,"rating":r},"rapid":{"games":9,"rating":r+40}}}) for n,r in (('Bot0',1500),('Alfabot',1810),('Betabot',2240)))+'\n')
                else: h.give({"error":"no"},404)
            def do_POST(h):
                p=h.path;b=h.body();form=dict(urllib.parse.parse_qsl(b));f.log.append('POST '+p+(' '+b if b and 'token' not in p else ''));w=p.strip('/').split('/')
                if p=='/api/token/test': h.give({b:{"userId":"bot0","scopes":"bot:play","expires":None}});return
                if p=='/api/bot/account/upgrade': f.title='BOT'
                elif w[1]=='challenge' and len(w)==3:
                    h.give({"id":"mineAAAA","status":"created"});threading.Timer(1,lambda:f.start('mineAAAA',w[2].title(),chess.BLACK)).start();return
                elif w[1]=='challenge' and w[3]=='accept': h.give({"ok":True});f.start(w[2],f.asks[w[2]],chess.WHITE);return
                elif w[1:3]==['bot','game']: h.give({"ok":True});f.games[w[3]].act(w[4:]);return
                h.give({"ok":True})
        s.server=ThreadingHTTPServer(('127.0.0.1',port),H);s.server.daemon_threads=True;threading.Thread(target=s.server.serve_forever,daemon=True).start();s.asks={}
    def tell(s,x):
        for q in s.events: q.put(x)
    def ask(s,id,name,rated=False,variant='standard',title=None):
        s.asks[id]=name
        s.tell({"type":"challenge","challenge":{"id":id,"url":"","status":"created","challenger":{"name":name,"id":name.lower(),"rating":1601,"title":title},"destUser":{"name":"Bot0","id":"bot0","title":"BOT","rating":1500},"variant":dict(VAR,key=variant),"rated":rated,"speed":"blitz","timeControl":{"type":"clock","limit":s.init,"increment":0,"show":"5+0"},"color":"random","perf":{"name":"Blitz"}}})
    def start(s,id,rival,bot): g=s.games[id]=Game(s,id,rival,bot);s.tell(g.start());g.next()
class Game:
    def __init__(g,f,id,rival,bot): g.f,g.id,g.rival,g.bot=f,id,rival,bot;g.b=chess.Board();g.q=[];g.status='started';g.winner=None;g.flags={};g.t=[f.init*1000]*2;g.at=time.time();g.offer_at=None;g.takeback_at=None
    def start(g): return {"type":"gameStart","game":{"gameId":g.id,"fullId":g.id,"color":"white" if g.bot else "black","compat":{"bot":True,"board":True}}}
    def state(g):
        x={"type":"gameState","moves":' '.join(m.uci() for m in g.b.move_stack),"wtime":g.t[0],"btime":g.t[1],"winc":0,"binc":0,"status":g.status,**g.flags}
        if g.winner: x['winner']=g.winner
        return x
    def listen(g):
        q=queue.Queue();me,ri={"id":"bot0","name":"Bot0","title":"BOT","rating":1500},{"id":g.rival.lower(),"name":g.rival,"title":None,"rating":1601}
        q.put({"id":g.id,"variant":VAR,"speed":"blitz","perf":{"name":"Blitz"},"rated":False,"createdAt":1,"white":me if g.bot else ri,"black":ri if g.bot else me,"initialFen":"startpos","clock":{"initial":g.f.init*1000,"increment":0},"type":"gameFull","state":g.state()});g.q.append(q);return q
    def tell(g):
        for q in g.q: q.put(g.state())
    def end(g,status,winner=None):
        if g.status!='started': return
        g.status,g.winner=status,winner;g.tell();g.f.tell({"type":"gameFinish","game":{"gameId":g.id}})
    def push(g,m):
        i=0 if g.b.turn else 1
        if len(g.b.move_stack)>1: g.t[i]-=int((time.time()-g.at)*1000)
        g.at=time.time();g.b.push(m);g.flags={};g.tell()
        if g.b.is_checkmate(): g.end('mate','black' if g.b.turn else 'white')
        elif g.b.is_stalemate(): g.end('stalemate')
        elif g.b.is_insufficient_material(): g.end('draw')
    def next(g):
        if g.status=='started' and g.b.turn!=g.bot: threading.Timer(g.f.delay,g.reply).start()
    def reply(g):
        if g.status=='started' and g.b.turn!=g.bot: g.push(random.choice(list(g.b.legal_moves)))
        n=len(g.b.move_stack);side='b' if g.bot else 'w'
        if g.offer_at and n>=g.offer_at: g.offer_at=None;g.flags={side+'draw':True};g.tell()
        elif g.takeback_at and n>=g.takeback_at: g.takeback_at=None;g.flags={side+'takeback':True};g.tell()
    def act(g,w):
        if w[0]=='move':
            m=chess.Move.from_uci(w[1]);assert m in g.b.legal_moves,w
            g.push(m);g.next()
        elif w[0]=='resign': g.end('resign','black' if g.bot else 'white')
        elif w[0] in('draw','takeback') and w[1]=='no': g.flags={};g.tell()
        elif w==['draw','yes']: g.end('draw')
