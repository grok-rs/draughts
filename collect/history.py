"""Once: how the 1.18 billion positions stored before the big collection grew, from the times in the file names, else of the upload."""
from huggingface_hub import HfApi
import re,json,collections
H=collections.Counter(); late=0
for f in HfApi().list_repo_tree('dromix/shashki-lab',path_in_repo='data',repo_type='dataset',recursive=True,expand=True):
    if getattr(f,'size',None) is None: continue
    m=re.search(r'-(1[78]\d{8})-',f.path); t=int(m[1]) if m else int(f.last_commit.date.timestamp()); late+=not m; H[-(-t//21600)*21600]+=f.size//16
n=0; out=[]
for k in sorted(H): n+=H[k]; out.append([k,n])
json.dump(out,open('history.json','w')); print(late,'by upload;',out[0],out[-1],len(out))
