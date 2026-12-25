import sys,os,time,subprocess,shutil,json,statistics as st
sys.path.insert(0,'workbench/briefs')
src=open('workbench/briefs/drive.py').read().replace("'target/smoke/debug/imperator'","'target/smoke/release/imperator'");exec(src)
B='/private/tmp/claude-501/s/287471830613/scratchpad/';M=B+'mod16';os.makedirs(M,exist_ok=True)
for f in ('maia3-79m.fp16.history.onnx','maia3-5m.fp16.onnx','stockfish'):
    if not os.path.lexists(M+'/'+f): os.symlink(os.path.abspath('models/'+f),M+'/'+f)
def fresh(n):
    d=B+n;shutil.rmtree(d,ignore_errors=True);os.makedirs(d);json.dump({"welcomed":True},open(d+'/settings.json','w'));return d
def ps(p): return [float(x) for x in subprocess.run(['ps','-o','rss=,pcpu=,cputime=','-p',str(p)],capture_output=True,text=True).stdout.replace(':',' ').split()]
def cpu(p): v=ps(p);return v[-2]*60+v[-1]
