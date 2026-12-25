exec(open('workbench/briefs/w1.py').read().split("def two():")[0].replace("'w1'","'w4'").replace('9451','9455').replace("w1_","w4_").replace("time.sleep(3)","time.sleep(.1)",1))
a.close();out=B+'w4out';shutil.rmtree(out,ignore_errors=True);os.makedirs(out)
def app(pick,port):
    global a
    a=App(port,env={'IMPERATOR_DATA':d,'IMPERATOR_MODELS':M,'IMPERATOR_SILENT':'1','IMPERATOR_PICK':pick});time.sleep(3)
def openg():
    a.act('Library','Tab');time.sleep(.6);r=a.buttons('ListItem');a.call2('click_element',{'elementHandle':list(r.values())[0][0],'button':'Left','action':'DoubleClick'});time.sleep(1)
app(B+'forty.pgn',9456);a.act('Library','Tab');time.sleep(.5);a.act('Open a PGN','Button');time.sleep(2);a.close()
for n,(kind,ext) in enumerate([('The position as an SVG','svg'),('The position as a PNG','png'),('The game as a GIF','gif'),('The review','html'),('The game as PGN','pgn')]):
    app(out+'/x.'+ext,9460+n)
    try:
        openg()
        if ext=='html':
            a.act('Coach','RadioButton');time.sleep(.4);a.act('Review this','Button');time.sleep(9)
        a.act('Export','Button');time.sleep(.6)
        if n==0: print(list(a.buttons('RadioButton')),list(a.buttons('ListItem')))
        a.act(kind,'Button');time.sleep(.4);a.shot('w4_'+ext);a.act('Save','Button');t=time.time()
        while time.time()-t<60 and not(os.path.exists(out+'/x.'+ext) and os.path.getsize(out+'/x.'+ext)): time.sleep(.2)
        time.sleep(2);a.shot('w4_'+ext+'2')
    except Exception as e: print(ext,'FAIL',repr(e)[:300]);a.shot('w4_'+ext+'_fail')
    a.close()
for f in sorted(os.listdir(out)): print(f,os.path.getsize(out+'/'+f))
