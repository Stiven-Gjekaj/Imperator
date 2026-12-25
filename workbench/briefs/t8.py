import sys;sys.path.insert(0,'workbench/briefs')
from t5 import *
def wel(a):
    a.shot('f0');a.act('I know my','RadioButton');a.shot('f1');a.put('Your blitz','1730');a.scroll(900);a.shot('f2');a.act('Start','Button');time.sleep(.5);a.shot('f3')
if __name__=='__main__':
    os.makedirs(B+'nomodels',exist_ok=True)
    os.environ['IMPERATOR_MODELS']=B+'nomodels'
    run('wel',9351,{'welcomed':False},wel)
    os.environ['IMPERATOR_PICK']='/Users/stiven/Documents/Works/Coding/Imperator/models'
    def fol(a):
        a.act('Use a folder');
        for i in range(40):
            time.sleep(1)
            if any(k.startswith('Use a folder') for k in a.buttons()) : continue
            if not any(k.startswith('Stop') for k in a.buttons()): break
        a.shot('f4');a.scroll(2000);a.act('Play','Button');time.sleep(4);a.shot('f5')
    import shutil;shutil.rmtree(B+'nomodels');os.makedirs(B+'nomodels')
    run('fol',9352,{'side':1,'human_time':False},fol);print(os.listdir(B+'nomodels'))
