"""Install the networks of the website that are public: python3 play/wasm/networks.py

Six of the seven are on Hugging Face. champion5-plus.bin is not, and where it is missing champion 5, which has the same
form, takes its place; then only `build.py --stand-ins` works. Files that are there already are checked and never replaced.
"""
import hashlib
from http.client import HTTPException
import json
from pathlib import Path
import time
import urllib.request

HERE = Path(__file__).resolve().parent
NETS = HERE.parents[1]/'shashki/nets'


def fetch(url, digest):
    for wait in (2, 5, 15, 40, None):
        try:
            with urllib.request.urlopen(url, timeout=60) as answer:
                data = answer.read()
            found = hashlib.sha256(data).hexdigest()
            if found == digest:
                return data
            error = f'{url} has the hash {found}, not {digest}'
        except (OSError, HTTPException) as problem:
            error = f'{url}: {problem}'
        print(error, flush=True)
        if wait is None:
            raise SystemExit('Gave up')
        time.sleep(wait)


def install():
    release = json.loads((HERE/'release.json').read_text())
    wanted = {'web-champion.bin': release['network_sha256'], 'web-endings.bin': release['endings_sha256'],
              **{f'bots/{name}': digest for name, digest in release['bots_sha256'].items()}}
    for name, real in wanted.items():
        path = NETS/name
        source, digest = release['public_names'].get(path.name, path.name), release['stand_in'].get(path.name, real)
        if path.exists():
            if hashlib.sha256(path.read_bytes()).hexdigest() not in (digest, real):
                raise SystemExit(f'{path} is another file. Move it away first.')
            print('there already', name)
            continue
        data = fetch(f'{release["public"]}/{source}', digest)
        path.parent.mkdir(parents=True, exist_ok=True)
        part = path.with_suffix('.part')
        part.write_bytes(data)
        part.rename(path)
        print('installed', name, 'from', source)


if __name__ == '__main__':
    install()
