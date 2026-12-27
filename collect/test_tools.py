"""Whether the real programs of Kaggle and Colab, in the versions that collect.yml installs, know what we ask of them: python test_tools.py.
The rehearsals pretend both programs, so without this a new version with other words would be noticed only on main. No login and no network."""
import os,re,subprocess,sys,tempfile
from pathlib import Path
ASKED={'kaggle':{'kernels push':['-p'],'kernels status':[],'kernels logs':[],'kernels output':['-p'],'datasets files':['-v','--page-size'],'datasets download':['-f','-p'],'datasets create':['-p','--public','-q'],'datasets metadata':['--update','-p']},
    'colab':{'new':['-s'],'exec':['-s','--timeout'],'stop':['-s'],'sessions':[],'usage':[],'download':['-s']}}
env={k:v for k,v in os.environ.items() if not k.startswith(('KAGGLE','COLAB'))}|dict(HOME=tempfile.mkdtemp(),PATH=f"{Path(sys.executable).parent}:{os.environ['PATH']}",COLUMNS='200',NO_COLOR='1',TERM='dumb')
for program,commands in ASKED.items():
    for c,options in commands.items():
        r=subprocess.run([program,*c.split(),'--help'],env=env,capture_output=True,text=True,timeout=120); known=set(re.findall(r'(?<![\w-])--?\w[\w-]*',r.stdout))
        assert r.returncode==0 and set(options)<=known,f'{program} {c}: {sorted(set(options)-known)} {(r.stdout+r.stderr)[-600:]}'
    print('ok  ',program,'knows its',len(commands),'commands')
from colab_cli.common import state; assert callable(state.get_session)
import requests,websocket; assert callable(requests.get) and callable(websocket.create_connection)
print('ok   and the parts of colab_cli that colab.py uses are there')
