"""Produce a self-contained Vercel project with server-only engine assets."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
PLAY = HERE.parent
OUT = HERE / 'target/site'


def linked(page):
    """The page with ways to online play and to the count of positions, which only the website has."""
    puzzles = '<a href="/puzzles"'
    assert page.count(puzzles) == 1
    return page.replace(puzzles, '<a href="/online">Online</a>' + puzzles).replace('</nav>', '<a href="/growth">Growth</a></nav>')


def build():
    release = json.loads((HERE/'release.json').read_text())
    net = PLAY.parent / 'shashki/nets/web-champion.bin'
    book = HERE/'book.json'
    bots = [(net.parent/'bots'/name, digest) for name, digest in release['bots_sha256'].items()]
    for asset, digest in [(net,release['network_sha256']), (net.parent/'web-endings.bin',release['endings_sha256']), (book,release['book_sha256'])] + bots:
        if hashlib.sha256(asset.read_bytes()).hexdigest() != digest:
            raise ValueError(f'Unexpected {asset.name} for {release["name"]}')
    subprocess.run(['cargo', '+1.100.1', 'build', '--locked', '--release',
                    '--target', 'wasm32-unknown-unknown'], cwd=HERE, check=True)
    # The composer of puzzles goes to the browser, so its messages must not name folders of this machine.
    subprocess.run(['cargo', '+1.100.1', 'build', '--locked', '--release', '--target', 'wasm32-unknown-unknown'],
                   cwd=HERE/'composer', check=True, env=dict(os.environ, RUSTFLAGS=f'--remap-path-prefix={Path.home()}=.'))
    for folder in ('api','public','private'):
        (OUT/folder).mkdir(parents=True, exist_ok=True)
    shutil.copyfile(HERE/'target/wasm32-unknown-unknown/release/champion.wasm', OUT/'private/champion.wasm')
    shutil.copyfile(HERE/'game.mjs', OUT/'api/game.mjs')
    for folder, asset in [('public','openings'), ('private','openings'), ('public','women'), ('private','book')]:
        source = book if asset == 'book' else PLAY/f'{asset}.json'
        data = json.loads(source.read_text())
        (OUT/folder/f'{asset}.json').write_text(json.dumps(data, separators=(',',':')))
    shutil.copyfile(HERE/'composer/target/wasm32-unknown-unknown/release/composer.wasm', OUT/'public/composer.wasm')
    puzzles = json.loads((PLAY.parent/'puzzles/puzzles.json').read_text())
    (OUT/'public/puzzles.json').write_text(json.dumps(
        [{k: p[k] for k in ('id','fen','moves','ideas','length','locked')} for p in puzzles], separators=(',',':')))
    page = (PLAY/'puzzles.html').read_text()
    for a, b in [('ask("/list", {})', 'fetch("/puzzles.json").then(r => r.json()).then(puzzles => ({puzzles, ratings: null}))'),
                 ('ms: 400', 'nodes: 25000')]:
        assert page.count(a) == 1
        page = page.replace(a, b)
    (OUT/'public/puzzles.html').write_text(linked(page))
    for asset in ('style.css','i18n.js','words.js','board.js','rvb.js','gif.js','composer.js','online.html','online.js','online.css','online.png','growth.html','growth.js'):
        shutil.copyfile(PLAY/asset,OUT/'public'/asset)
    page = (PLAY/'index.html').read_text().replace('{{OPPONENT}}',release['name'] + '</span> · <span>Endgames by principle, no tables')
    page = page.replace('id="prove"', 'id="prove" hidden')
    # The website has no prover: play.py starts it as a program beside the engine.
    assert page.count('id="proving"') == 1
    page = page.replace('id="proving"', 'id="proving" hidden')
    a, b = page.index('<label>Engine thinks'), page.index('</select></label>',page.index('<label>Engine thinks'))
    page = page[:a]+'''<label>Search nodes<select id="ms"><option value="25000">25,000</option>
      <option value="100000">100,000</option><option value="500000" selected>500,000</option>'''+page[b:]
    page = page.replace('ms:+$("ms").value', 'nodes:+$("ms").value')
    (OUT/'public/index.html').write_text(linked(page))
    for asset in ('gif.mjs','online.mjs'):
        shutil.copyfile(HERE/asset, OUT/'api'/asset)
    for asset in ('pen.mjs','letters.json','rooms.mjs','store.mjs','bots.mjs'):
        shutil.copyfile(HERE/asset, OUT/'private'/asset)
    (OUT/'private/words.mjs').write_text((PLAY/'words.js').read_text() + 'export {WORDS};\n')
    languages = (PLAY/'i18n.js').read_text().partition('// From here on only for pages')[0]
    (OUT/'private/draw.mjs').write_text(languages + ''.join((PLAY/name).read_text() for name in ('words.js','board.js','gif.js'))
                                        + '\nexport const speak = code => { lang = code; };\nexport {film, scenes, painter, readCode, writeCode, WIDTH, HEIGHT, ZOOM};\n')
    config = dict(outputDirectory='public', functions={f'api/{name}.mjs':dict(includeFiles='private/**',maxDuration=most) for name, most in [('game',10),('gif',30),('online',10)]},
                  rewrites=[dict(source='/'+action,destination='/api/game?action='+action) for action in ['state','go','line']]
                  + [dict(source='/puzzles',destination='/puzzles.html'), dict(source='/gif/:code',destination='/api/gif?code=:code'),
                     dict(source='/growth',destination='/growth.html'), dict(source='/online',destination='/online.html'), dict(source='/r/:code',destination='/online.html')]
                  + [dict(source='/online/'+action,destination='/api/online?action='+action) for action in ['lobby','room','player','act']])
    (OUT/'vercel.json').write_text(json.dumps(config, indent=2))
    print(OUT)


if __name__ == '__main__':
    build()
