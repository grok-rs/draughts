"""Signs in to Colab for the scheduled runs and puts the login into the secret COLAB_TOKEN of the environment `colab`. Run it yourself, in a terminal:
~/.local/share/uv/tools/google-colab-cli/bin/python collect/colab_login.py
It asks for Colab and the e-mail address only: not for Google Cloud and not for Drive, which `colab` itself would ask for. The login is not shown or saved
here. To take it back: https://myaccount.google.com/connections"""
import json,os,subprocess,sys,tempfile
from importlib import resources
from google_auth_oauthlib.flow import InstalledAppFlow
from colab_cli.auth import REMOTE_REDIRECT_URI
SCOPES=['openid','https://www.googleapis.com/auth/userinfo.email','https://www.googleapis.com/auth/colaboratory']
flow=InstalledAppFlow.from_client_config(json.loads(resources.files('colab_cli').joinpath('oauth_config.json').read_text()),SCOPES); flow.redirect_uri=REMOTE_REDIRECT_URI
print('Open this address, sign in with the account that has the Colab units, and copy the code:\n\n'+flow.authorization_url(prompt='consent',token_usage='remote')[0]+'\n')
flow.fetch_token(code=input('Code: ').strip()); login=flow.credentials.to_json()
granted=set(flow.oauth2session.token.get('scope') or []); granted=set(granted.split()) if isinstance(granted,str) else granted
if any('cloud-platform' in x or 'drive' in x for x in granted): sys.exit('Google gave more than was asked for. Nothing was stored.')
# Tried as a run on GitHub would use it: an empty home folder and no keyring.
with tempfile.TemporaryDirectory() as home:
    os.makedirs(home+'/.config/colab-cli'); f=os.open(home+'/.config/colab-cli/token.json',os.O_WRONLY|os.O_CREAT,0o600); os.write(f,login.encode()); os.close(f)
    r=subprocess.run([os.path.join(os.path.dirname(sys.executable),'colab'),'usage'],env={**os.environ,'HOME':home,'PYTHON_KEYRING_BACKEND':'keyring.backends.fail.Keyring'},stdin=subprocess.DEVNULL,capture_output=True,text=True,timeout=90)
if 'balance' not in r.stdout: sys.exit('Colab did not accept this login. Nothing was stored.\n'+r.stderr[-600:])
print(r.stdout.strip().splitlines()[0])
subprocess.run(['gh','secret','set','COLAB_TOKEN','--env','colab','-R','grok-rs/draughts'],input=login,text=True,check=True); print('Stored as the secret COLAB_TOKEN.')
